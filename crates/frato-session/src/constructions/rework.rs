//! Working out what new recipes mean for the elements: parts, joints and assemblies follow, handwork stays.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use frato_command::{CommandError, Message, plural};
use frato_geom::{DVec3, Frame};
use frato_materials::Materials;
use frato_timber::line::{self, Place};
use frato_timber::{Element, ElementId, Joint, JointId, JointParams, Model, Turned};

use super::kept::{Construction, GONE, Made, in_new_layer};
use super::plates::{Stops, other_piece, plate, plates_by_place};
use super::{MAX_CONSTRUCTIONS, MAX_UNITS};
use crate::aged::Aged;
use crate::along;
use crate::commands::{geometry_error, model_error, refused};
use crate::detail_use::{say_unruled, unruled};
use crate::doc::{Doc, ORDER, PRODUCTION};
use crate::element_screws::{ElementScrews, go_with_pieces, go_with_starts};
use crate::elements::{follow_elements, say_guessed};
use crate::fit::{say_kept_cuts, say_lost_cuts};
use crate::floor_girders::lost_its_girder;
use crate::floor_walls::Followed;
use crate::former::{Former, beginning};
use crate::former_elements::{by_unit, is_divided_anew, say_divided_anew};
use crate::gables;
use crate::handwork::{
    PLACE, alike, as_wanted, is_another, keep_difference, merged, merged_joint, on_it,
};
use crate::heads::{at_the_cut, follow_the_cut};
use crate::lifting::aloft;
use crate::names::Names;
use crate::partly::{self, Counts, Old, count_whole, partly};
use crate::passed_by::{keep_rows, said_loss};
use crate::recipe::{
    Built, BuiltJoint, BuiltPart, Motion, Planned, Plans, Recipe, moved_layers, settled,
};
use crate::refastening::fasten_new;
use crate::roof_joins::{at_other_layers, say_other_lengths};
use crate::roof_layers::Supports;
use crate::roof_plan::RoofPlan;
use crate::storey_lap;
use crate::wall_plan::{assumed, uncut};

/// A unit may have been placed as a whole by editing its outline. Compare
/// all its members in the frame of one of them, including their shapes.
/// A reversed baseline is ambiguous: exchanging start and end is not a turn.
/// Explicit moves and turns have already been applied to the model at this point.
fn moved_together(members: &[(ElementId, &Element, &Element)]) -> bool {
    let Some((_, first, last)) = members.first() else {
        return false;
    };
    let (from, to) = (first.frame, last.frame);
    let trace = from.x().dot(to.x()) + from.y().dot(to.y()) + from.z().dot(to.z());
    if members.len() < 2 || trace <= -1.0 + 1e-10 {
        return false;
    }
    let motion = Motion::Place { from, to };
    members.iter().all(|(_, old, new)| {
        let Ok(frame) = motion.frame(&old.frame) else {
            return false;
        };
        let mut placed = (*old).clone();
        placed.frame = frame;
        !is_another(&placed, new)
    })
}

/// A longer or shorter run with one fixed end is still the same timber.
/// A matching number alone says nothing about a new layout of the members.
fn stretched(old: &Element, new: &Element) -> bool {
    if old.section().is_none()
        || old.section() != new.section()
        || old.frame.x().distance(new.frame.x()) > 1e-6
        || old.frame.y().distance(new.frame.y()) > 1e-6
    {
        return false;
    }
    let end = |part: &Element| part.frame.origin() + part.frame.x() * part.length();
    old.frame.origin().distance(new.frame.origin()) < 1e-4 || end(old).distance(end(new)) < 1e-4
}

fn reset_members(
    before: &Construction,
    after: &Construction,
    was: &Model,
    now: &Model,
    reset: &mut BTreeSet<ElementId>,
) {
    if !matches!(
        after.recipe,
        Recipe::Walls(_) | Recipe::Timberwall(_) | Recipe::Floor(_) | Recipe::Roof(_)
    ) {
        return;
    }
    let mut units = BTreeMap::<u32, Vec<_>>::new();
    let mut changed = BTreeSet::new();
    let mut old: BTreeMap<_, _> = before.parts().map(|(unit, id)| (id, unit)).collect();
    for (unit, id) in after.parts() {
        if old.remove(&id) != Some(unit) {
            changed.insert(unit);
            if was.element(id).is_some() {
                reset.insert(id);
            }
            continue;
        }
        if let Some(pair) = was.element(id).zip(now.element(id)) {
            units.entry(unit).or_default().push((id, pair.0, pair.1));
        }
    }
    changed.extend(old.into_values());
    for (unit, members) in units {
        if !changed.contains(&unit) && moved_together(&members) {
            continue;
        }
        for (id, a, b) in members {
            if is_another(a, b) && !stretched(a, b) {
                reset.insert(id);
            }
        }
    }
}

/// Name marked walls changed by their neighbours, not edits to the wall itself or its openings.
fn changed_corners(before: &[Arc<Construction>], was: &Model, doc: &Doc) -> Option<Message> {
    if doc.building.is_empty() {
        return None;
    }
    fn bodies<'a>(c: &Construction, model: &'a Model, wall: u32) -> Vec<&'a Element> {
        let start = format!("w{wall}/");
        c.part_keys()
            .filter(|(k, _)| k.starts_with(&start))
            .filter_map(|(_, id)| model.element(id))
            .collect()
    }
    let mut changed = BTreeSet::new();
    for old in before {
        let Recipe::Walls(previous) = &old.recipe else {
            continue;
        };
        for wall in &previous.set.walls {
            let id = wall.id.0;
            if doc.building.mark("wall", id).is_none() {
                continue;
            }
            let unchanged = |c: &&Construction| match &c.recipe {
                Recipe::Walls(p) if p.wall(id) == Some(wall) => {
                    let here = |o: &&frato_wall::Opening| o.wall == wall.id;
                    let openings = previous.set.openings.iter().filter(here);
                    openings.eq(p.set.openings.iter().filter(here))
                }
                _ => false,
            };
            if let Some(now) = doc.constructions.iter().find(unchanged) {
                let a = bodies(old, was, id);
                let b = bodies(now, &doc.model, id);
                if a.len() != b.len() || a.into_iter().zip(b).any(|(x, y)| is_another(x, y)) {
                    changed.insert(id);
                }
            }
        }
    }
    let (en, de) = gables::listed(&changed);
    (!changed.is_empty()).then(|| Message::new(
        format!("Corners or junctions changed on marked walls: {en}. Undo restores them."),
        format!("Geänderte Ecken oder Anschlüsse an gekennzeichneten Wänden: {de}. Rückgängig stellt sie wieder her."),
    ))
}

/// Most elements one note names.
const MOST_NAMED: usize = 10;

/// How many characters a list of parts with long remarks may have before the next one is only counted. A note cut off further
/// on would lose the count.
const ROOM: usize = 1500;

/// What a command wants of the constructions.
#[derive(Clone)]
pub(crate) struct Change {
    /// Every construction of the drawing as it shall be.
    pub plans: Plans,
    /// Explicit roof.layers also lays on moved rafters when the settings are unchanged.
    pub lay: BTreeSet<u32>,
    /// The units whose elements were moved already, by construction, and how.
    pub(super) moved: Option<(BTreeMap<u64, BTreeSet<u32>>, Motion)>,
    /// Elements that are plain parts from now on.
    pub(super) freed: BTreeSet<ElementId>,
    /// Keys of parts for which nothing done by hand counts any more.
    pub reset: BTreeSet<String>,
    /// The units that are worked out by the rules of today, by construction. What was done by hand stays.
    pub(super) anew: BTreeMap<u64, BTreeSet<u32>>,
    /// Constructions whose elements are there already although the drawing does not know them yet:
    /// what a recipe would have made where they are, and what became of it.
    pub(super) copies: Vec<(Built, Made)>,
    /// Parts of an older roof that will be new in the copy.
    pub(super) copied_new: BTreeSet<String>,
    /// The rows of screws between those.
    pub(super) rows: ElementScrews,
    /// What to say of the things that went along. It comes after what no longer fits and before the remarks
    /// of the constructions: the window shows the first few notes only.
    pub along: Vec<Message>,
    /// Constructions that only went along or were moved: what they remarked before is not said again.
    pub quiet: BTreeSet<u64>,
    /// Whether what lies on walls was to go along with them.
    pub takes: bool,
}

impl Change {
    pub fn to(plans: Plans) -> Self {
        Self {
            plans,
            lay: BTreeSet::new(),
            moved: None,
            freed: BTreeSet::new(),
            reset: BTreeSet::new(),
            anew: BTreeMap::new(),
            copies: Vec::new(),
            copied_new: BTreeSet::new(),
            rows: ElementScrews::default(),
            along: Vec::new(),
            quiet: BTreeSet::new(),
            takes: false,
        }
    }
}

pub(super) fn too_many() -> CommandError {
    refused(
        format!("A drawing may hold {MAX_UNITS} constructions at most."),
        format!("Eine Zeichnung kann höchstens {MAX_UNITS} Konstruktionen enthalten."),
    )
}

/// The pieces of one rafter one after the other, from this length on.
fn in_turn(mut pieces: Vec<(DVec3, frato_roof::Member)>, mut end: f64) -> Vec<frato_roof::Member> {
    // Several rafters may have been sawn through at the same station.
    pieces.sort_by(|(a, _), (b, _)| a.x.total_cmp(&b.x).then(a.y.abs().total_cmp(&b.y.abs())));
    let mut all = Vec::new();
    for (at, piece) in pieces {
        if at.x >= end - 0.001 && at.x + piece.length > end + 0.001 {
            end = at.x + piece.length;
            all.push(piece);
        }
    }
    all
}

/// Resolve the same hand edits as `apply` before laying the layers. A new
/// or reset rafter will be exactly as drawn by the recipe.
pub(super) fn retained_rafters<'a>(
    model: &Model,
    made: &Made,
    reset: &BTreeSet<String>,
    previous: Option<&HashMap<&str, &BuiltPart>>,
    members: impl Iterator<Item = (&'a frato_roof::Member, &'a BuiltPart)>,
) -> Result<Supports, Message> {
    let mut changed = Supports::new();
    let free = || RoofPlan::loose(model, made.parts.values().copied());
    let mut loose = None;
    for (member, part) in members {
        let key = part.key.as_str();
        if !member.role.carries_roof() || reset.contains(key) {
            continue;
        }
        if made.lacks_part(key) {
            // The piece with the key may have been sawn off and deleted: what is left still carries.
            let free = loose.get_or_insert_with(free);
            let left = RoofPlan::continuations(free, member, None, member.length).collect();
            changed.insert(member.key, in_turn(left, 0.0));
            continue;
        }
        let Some(is) = made.parts.get(key).and_then(|id| model.element(*id)) else {
            continue;
        };
        // At file open the members in the model are already in their final places.
        let was = match previous {
            Some(parts) => {
                let Some(was) = parts.get(key) else { continue };
                *was
            }
            None => part,
        };
        if !is_another(&was.element, is) {
            continue;
        }
        let (next, _) = merged(was, is, part)
            .map_err(|error| Message::from(&frato_timber::ModelError::Geometry(error)))?;
        if !is_another(&part.element, &next) {
            continue;
        }
        let mut pieces: Vec<_> = RoofPlan::support(member, &next).into_iter().collect();
        if is.length() < was.element.length() - 0.001 {
            let free = loose.get_or_insert_with(free);
            let tail =
                RoofPlan::continuations(free, member, Some(is), was.element.length()).collect();
            pieces.extend(in_turn(tail, is.length()));
        }
        changed.insert(member.key, pieces);
    }
    Ok(changed)
}

/// Changes the constructions of the drawing, and their elements and joints with them. On an error
/// the document is of no use any more; the caller works on a copy.
pub(crate) fn rework(
    doc: &mut Doc,
    change: Change,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    let present: Vec<&Recipe> = doc.constructions.iter().map(|c| &c.recipe).collect();
    let unruled_before = unruled(present.iter().copied());
    let guessed_before: BTreeSet<String> = present.iter().flat_map(|own| own.guessed()).collect();
    let aged = doc.constructions.iter().filter_map(Construction::aged_roof);
    let aged: BTreeSet<u32> = aged.collect();
    let copied_gaps = (!change.copies.is_empty()).then(|| {
        gables::gaps(&change.plans, |id| {
            !doc.constructions.items.contains_key(id)
        })
    });
    let plans = settled(
        change.plans,
        &doc.building,
        &present,
        &aged,
        change.along,
        notes,
    );
    let (plans, mut left) = plans.map_err(CommandError::Refused)?;
    let was = doc.constructions.plans();
    if change.takes {
        along::still_meet(&was, &plans).map_err(CommandError::Refused)?;
        left = left.and_then(|left| along::only_tied(&was, &plans, &doc.strays, left, notes));
    }
    along::name_far_out(&was, &plans, &doc.strays, &mut left, notes);
    notes.extend(storey_lap::remarks(&was, &plans));
    let strays = along::left(&was, &plans, &doc.strays);
    along::offer(&was, &plans, &strays, &mut left, notes);
    along::name_over_air(&was, &plans, &doc.strays, notes);
    along::name_off_floor(&was, &plans, left.as_ref(), notes);
    doc.strays = strays;
    doc.aloft = aloft(&was, &plans, &doc.aloft, notes);
    let plates = at_other_layers(doc, &plans);
    // Where a wall ends at such a roof in another way now, the roof has to be as the wall sees it.
    let mut asked = BTreeSet::new();
    if !aged.is_empty() {
        asked = gables::asked(&plans, &present);
    }
    // The other remarks on copies were made about the originals.
    let copying = !change.copies.is_empty();
    let units: usize = plans.values().map(|plan| plan.recipe.units().len()).sum();
    if plans.len() > MAX_CONSTRUCTIONS || units > MAX_UNITS {
        return Err(too_many());
    }
    // Only what changes is worked out: all parts of it before, and all after.
    let current = &doc.constructions.items;
    let resets = |c: &Construction| {
        let mut keys = c.made.parts.keys().chain(&c.made.deleted);
        keys.any(|key| change.reset.contains(key))
    };
    // What was moved and then set back is as before, but its elements are not there any more.
    let moved = change.moved.as_ref();
    let is_moved = |id: u64| moved.is_some_and(|(units, _)| units.contains_key(&id));
    let is_asked = |c: &Construction| c.aged_roof().is_some_and(|roof| asked.contains(&roof));
    let is_anew =
        |id: u64| {
            change.anew.contains_key(&id) || current.get(&id).is_some_and(|c|
        matches!(&c.recipe, Recipe::Roof(roof) if change.lay.contains(&roof.number)))
        };
    // A seat moves with its tie even when the upper edge of the wall has not moved at all.
    let seats = super::gable_seats::changed(&was, &plans);
    let is_changed =
        |c: &Construction| seats.contains(&c.id) || plans.get(&c.id) != Some(&c.planned());
    let before: Vec<Arc<Construction>> = current
        .values()
        .filter(|c| resets(c) || is_moved(c.id) || is_anew(c.id) || is_asked(c) || is_changed(c))
        .cloned()
        .collect();
    let touched: BTreeSet<u64> = before.iter().map(|c| c.id).collect();
    gables::say_gaps(&was, copied_gaps, &plans, &touched, notes);
    let after: Vec<(u64, Planned)> = plans
        .into_iter()
        .filter(|(id, _)| touched.contains(id) || !current.contains_key(id))
        .collect();

    // Elements are divided by what they weigh in this drawing.
    let table = Materials::new(&doc.materials, &[]);
    let mut after = after;
    for (_, plan) in &mut after {
        plan.recipe.weigh_by(&table);
    }

    let mut old = Built::default();
    let mut made = Made::default();
    // A row placed by hand, or a hole ready to fill, takes precedence over a new wall pin.
    let mut pinned = BTreeSet::new();
    if before
        .iter()
        .any(|c| matches!(c.recipe, Recipe::Timberwall(_)))
    {
        for row in doc.model.fasteners() {
            pinned.extend(row.shafts.iter().filter_map(|s| s.tenon));
        }
        pinned.extend(
            doc.model
                .peg_drillings()
                .into_iter()
                .map(|(tenon, ..)| tenon),
        );
    }
    let mut remarked: Vec<Message> = Vec::new();
    // What is said of a wall or a floor is said once.
    let is_quiet = |id: u64, recipe: &Recipe| {
        change.quiet.contains(&id) || matches!(recipe, Recipe::Walls(_) | Recipe::Floor(_))
    };
    // Those with parts of another version that only get other words keep them where they are.
    let mut kept: BTreeMap<u64, (Built, Former)> = BTreeMap::new();
    let mut aged = Aged::default();
    aged.added.extend(change.copied_new);
    // Roofs with the elements of an earlier version that get those of today.
    let mut divided_anew: Vec<&(u64, Planned)> = Vec::new();
    let mut renewed: BTreeSet<u32> = BTreeSet::new();
    // Walls of another version stay as they are where the change does not reach them.
    let mut counts = Counts::new();
    let is_old = |c: &Construction| !c.former.is_empty() && matches!(c.recipe, Recipe::Walls(_));
    let has_old_walls = before.iter().any(|c| is_old(c));
    let mut old_walls: Vec<Old> = Vec::new();
    for construction in &before {
        let recipe = &construction.recipe;
        let mut built = construction.built()?;
        keep_empty_pins(&doc.model, construction, &mut built, &pinned);
        if !construction.former.is_empty() {
            let former = &construction.former;
            let build = |recipe: &Recipe| former.build(recipe).map_err(CommandError::Refused);
            let today = build(recipe)?;
            let next = after.iter().find(|(id, _)| *id == construction.id);
            let next = next.filter(|(id, next)| {
                let is_free = !(resets(construction)
                    || is_moved(*id)
                    || is_anew(*id)
                    || is_asked(construction));
                is_free && recipe.says_the_same(&next.recipe)
            });
            let next = match next {
                Some((_, next)) => {
                    let after = build(&next.recipe)?;
                    after
                        .is_like(&today)
                        .then_some((after, next.recipe.lifts()))
                }
                None => None,
            };
            if let Some((next, lifts)) = next {
                let (former, made) = (&construction.former, &construction.made);
                let reworded = former.reworded(built.clone(), (today, next), made, lifts);
                kept.insert(construction.id, reworded);
            } else if !matches!(recipe, Recipe::Walls(_)) {
                let mut today = today;
                if former.has_former_elements() {
                    // What was found then is not what will be told now.
                    built.said_once.clear();
                    today = recipe.build().map_err(CommandError::Refused)?;
                    if matches!(recipe, Recipe::Roof(_)) {
                        divided_anew.extend(after.iter().find(|(id, _)| *id == construction.id));
                    }
                }
                aged.add(&built, &today, &construction.made, |_| true);
                renewed.extend(construction.aged_roof());
                if matches!(recipe, Recipe::Floor(_)) {
                    count_whole(recipe, &built, &today, &mut counts);
                }
            }
        }
        if let Recipe::Walls(plan) = recipe
            && has_old_walls
            && !kept.contains_key(&construction.id)
        {
            let units = moved.and_then(|(units, _)| units.get(&construction.id));
            let mut meant = units.cloned().unwrap_or_default();
            meant.extend(change.anew.get(&construction.id).into_iter().flatten());
            meant.extend(change.reset.iter().filter_map(|key| plan.wall_of(key)));
            old_walls.push(Old {
                plan,
                was: built.clone(),
                today: recipe.build().map_err(CommandError::Refused)?,
                made: &construction.made,
                former: &construction.former,
                meant,
            });
        }
        if is_quiet(construction.id, recipe) {
            remarked.extend(built.notes.iter().cloned());
        }
        remarked.append(&mut built.said_once);
        if let Some((moved, motion)) = &change.moved
            && let Some(units) = moved.get(&construction.id)
        {
            let meant = |key: &str| {
                recipe
                    .unit_of(key)
                    .is_some_and(|unit| units.contains(&unit))
            };
            built.shift(meant, motion).map_err(geometry_error)?;
        }
        old.append(built);
        made.append(construction.made.clone());
    }
    for (built, copy) in change.copies {
        old.append(built);
        made.append(copy);
    }
    made.parts.retain(|_, id| !change.freed.contains(id));
    made.joints.retain(|_, id| {
        let elements = doc.model.joint(*id).map(|joint| joint.elements());
        let mut elements = elements.unwrap_or_default().into_iter();
        !elements.any(|element| change.freed.contains(&element))
    });

    let mut bare = Vec::new();
    let mut previous_rows = Vec::new();
    // Index only independent joints. A generated joint must not block its own
    // replacement, nor may a drill hole alone count as a fastening.
    let manual = std::cell::LazyCell::new(|| {
        let owned = doc.made_joints();
        let mut held = BTreeMap::<ElementId, Vec<_>>::new();
        for joint in doc
            .model
            .joints()
            .filter(|j| j.enabled && !owned.contains(&j.id))
        {
            match &joint.params {
                JointParams::Tenon(_)
                | JointParams::Hanger(_)
                | JointParams::Bracket(_)
                | JointParams::Dovetail(_) => {}
                JointParams::Fastener(row)
                    if row.parts.kind == frato_timber::FastenerKind::Screw => {}
                _ => continue,
            }
            for id in joint.elements() {
                held.entry(id).or_default().push(joint);
            }
        }
        held
    });
    let mut supports = BTreeMap::new();
    let mut new = Built::default();
    let mut outlines = Vec::with_capacity(after.len());
    let mut elements = Vec::with_capacity(after.len());
    let mut screws = Vec::with_capacity(after.len());
    let mut formers: BTreeMap<u64, Former> = BTreeMap::new();
    for (id, plan) in &after {
        let mut built = match kept.remove(id) {
            Some((mut built, former)) => {
                formers.insert(*id, former);
                if let Some(c) = current.get(id) {
                    supports.insert(*id, c.supports.clone());
                }
                // They are about what was made then.
                built.notes.clear();
                built
            }
            None => {
                let built = match &plan.recipe {
                    Recipe::Roof(roof) if !roof.layers.is_empty() => {
                        let words = current.get(id).filter(|c| {
                            !is_anew(*id)
                                && !resets(c)
                                && !is_moved(*id)
                                && !is_asked(c)
                                && c.recipe.says_the_same(&plan.recipe)
                        });
                        let built = roof.build_on(|members, parts| {
                            let changed = if let Some(kept) = words {
                                kept.supports.clone()
                            } else {
                                // The battens lie on the rafters by the numbers these will have.
                                let from = current
                                    .get(id)
                                    .map(|c| counted_anew(&c.recipe, &plan.recipe));
                                let moved =
                                    rows_by_place(&old.parts, parts, &from.unwrap_or_default());
                                let keys = old.parts.iter().map(|p| in_new_layer(&p.key, &moved));
                                let keys: Vec<String> = keys.collect();
                                let previous =
                                    keys.iter().map(String::as_str).zip(&old.parts).collect();
                                let mut made = made.clone();
                                made.follow_layers(&moved);
                                retained_rafters(
                                    &doc.model,
                                    &made,
                                    &change.reset,
                                    Some(&previous),
                                    members.iter().zip(parts),
                                )?
                            };
                            supports.insert(*id, changed.clone());
                            Ok(changed)
                        });
                        built.and_then(|built| plan.recipe.in_storeys(built))
                    }
                    _ => plan.recipe.build(),
                }
                .map_err(CommandError::Refused)?;
                match &plan.recipe {
                    Recipe::Walls(walls) => {
                        let olds = old_walls.iter();
                        let is_own = |old: &&Old| {
                            let mut own = old.plan.set.walls.iter();
                            own.any(|wall| walls.wall(wall.id.0).is_some())
                        };
                        let olds: Vec<&Old> = olds.filter(is_own).collect();
                        if olds.is_empty() {
                            built
                        } else {
                            let said = (&mut counts, &mut aged);
                            let (built, former) = partly(walls, built, &olds, said);
                            formers.insert(*id, former);
                            built
                        }
                    }
                    _ => built,
                }
            }
        };
        if let Some(was) = current.get(id) {
            // After screws → tenons → hangers the previous rule says tenons,
            // but an edited row may still be there, even across a spell of none.
            let changed_kind = match (&was.recipe, &plan.recipe) {
                (Recipe::Roof(a), Recipe::Roof(b)) => {
                    a.rules.trimmer_joint != b.rules.trimmer_joint
                }
                (Recipe::Floor(a), Recipe::Floor(b)) => a.opening_joint() != b.opening_joint(),
                _ => false,
            };
            if changed_kind {
                for joint in &built.joints {
                    if built.trimmer_ends.contains_key(&joint.key)
                        && !matches!(joint.params, JointParams::Fastener(_))
                        && let Some(id) = was
                            .made
                            .joints
                            .get(&joint.key)
                            .or_else(|| was.made.freed_joints.get(&joint.key))
                    {
                        previous_rows.push(*id);
                    }
                }
            }
            let mut kept = BTreeSet::new();
            for (key, ([guest, host], note)) in &built.trimmer_ends {
                let Some((a, b)) = was.made.parts.get(guest).zip(was.made.parts.get(host)) else {
                    continue;
                };
                let Some(joint) = manual
                    .get(a)
                    .into_iter()
                    .flatten()
                    .find(|j| j.elements().contains(b))
                else {
                    continue;
                };
                // A former recipe joint edited by hand can rejoin its rule
                // when that kind is wanted again (including its reset).
                if was.made.freed_joints.get(key) == Some(&joint.id)
                    && (change.reset.contains(guest)
                        || change.reset.contains(host)
                        || built.joints.iter().any(|j| {
                            j.key == *key
                                && std::mem::discriminant(&j.params)
                                    == std::mem::discriminant(&joint.params)
                        }))
                {
                    continue;
                }
                // What the same rule put there stays beside it: a screw may only secure the tenon.
                let own = was.made.joints.get(key);
                if !changed_kind
                    && own.is_some_and(|id| doc.model.joint(*id).is_some())
                    && built.joints.iter().any(|j| j.key == *key)
                {
                    continue;
                }
                kept.insert(key.clone());
                built.bare_ends.remove(key);
                if let Some(note) = note
                    && let Some(i) = built.notes.iter().position(|n| n == note)
                {
                    built.notes.remove(i);
                }
            }
            // Also without a rule of its own for openings nothing is left out in silence.
            let is_left_out = built
                .joints
                .iter()
                .any(|j| kept.contains(&j.key) && !was.made.deleted_joints.contains(&j.key));
            if !kept.is_empty() {
                built.restore_shoulders(|key, _| kept.contains(key), &BTreeSet::new());
                built.joints.retain(|j| !kept.contains(&j.key));
                if !built
                    .joints
                    .iter()
                    .any(|j| matches!(j.params, JointParams::Fastener(_)))
                {
                    let approval = crate::roof_plan::ties::end_grain();
                    built.notes.retain(|n| n != &approval);
                }
            }
            let explicit = match &plan.recipe {
                Recipe::Roof(roof) => roof.rules.trimmer_joint.is_some(),
                Recipe::Floor(floor) => floor.trimmer_joint.is_some(),
                _ => false,
            };
            if is_left_out || explicit && !kept.is_empty() {
                let count = kept.len();
                built.notes.push(if count == 1 {
                    Message::new(
                        "1 end keeps its joint made by hand.",
                        "1 Ende behält seine von Hand gesetzte Verbindung.",
                    )
                } else {
                    Message::new(
                        format!("{count} ends keep their joints made by hand."),
                        format!("{count} Enden behalten ihre von Hand gesetzten Verbindungen."),
                    )
                });
            }
            built.restore_shoulders(
                |key, _| was.made.deleted_joints.contains(key),
                &change.reset,
            );
            keep_empty_pins(&doc.model, was, &mut built, &pinned);
        }
        if is_quiet(*id, &plan.recipe) {
            built.notes.retain(|note| !remarked.contains(note));
        }
        built.said_once.retain(|note| !remarked.contains(note));
        if !built.bare_ends.is_empty() {
            bare.push((
                matches!(plan.recipe, Recipe::Roof(_)),
                std::mem::take(&mut built.bare_ends),
            ));
        }
        if let Recipe::Roof(roof) = &plan.recipe {
            roof.say_what_helps(&built.large, &mut built.said_once);
            if divided_anew.iter().any(|(own, _)| own == id) && !built.elements.is_empty() {
                built.said_once.insert(0, roof.say_divided_anew());
            }
        }
        built
            .notes
            .splice(0..0, std::mem::take(&mut built.said_once));
        if built.parts.is_empty()
            && let Some(reason) = plan.recipe.needs_parts()
        {
            return Err(CommandError::Refused(reason));
        }
        outlines.push(std::mem::take(&mut built.outlines));
        elements.push(built.elements.clone());
        screws.push(std::mem::take(&mut built.screws));
        new.append(built);
    }
    drop(manual);
    // The walls under a roof that is worked out by other rules now end where it is now.
    if !renewed.is_empty() {
        let today = gables::as_today(&doc.constructions.plans(), &renewed);
        for construction in &before {
            if let Some(today) = today.get(&construction.id)
                && let Ok(today) = today.recipe.build()
            {
                let was = construction.built()?;
                aged.add(&was, &today, &construction.made, |_| true);
            }
        }
    }
    let moved = moved_layers(
        before.iter().map(|construction| &construction.recipe),
        after.iter().map(|(_, plan)| &plan.recipe),
    );
    let mut follow = |moved: &HashMap<String, Option<String>>, old: &mut Built, made: &mut Made| {
        if moved.is_empty() {
            return;
        }
        made.follow_layers(moved);
        let parts = old.parts.iter_mut().map(|part| &mut part.key);
        let joints = old.joints.iter_mut().map(|joint| &mut joint.key);
        let elements = old.elements.iter_mut().flat_map(|own| &mut own.parts);
        for key in parts.chain(joints).chain(elements) {
            *key = in_new_layer(key, moved);
        }
        let added = std::mem::take(&mut aged.added).into_iter();
        aged.added = added.map(|key| in_new_layer(&key, moved)).collect();
    };
    follow(&moved, &mut old, &mut made);
    // Rename the timber once, not its individual bores, screws or grooves.
    let mut changed_lines = BTreeMap::new();
    let mut counted = Counted::default();
    let mut turned = BTreeMap::new();
    for (id, plan) in &after {
        let Some(old) = current.get(id) else { continue };
        turned.append(&mut counted_anew(&old.recipe, &plan.recipe));
        let spaced = &mut counted.spaced;
        match (&old.recipe, &plan.recipe) {
            (Recipe::Walls(a), Recipe::Walls(b)) => {
                for wall in &b.set.walls {
                    // A change at either plate or at an opening can move just one end of a row.
                    if let Some(p) = a.wall(wall.id.0) {
                        let grid = |w: &frato_wall::Wall| {
                            let (f, b) = (&w.framing, &w.battens);
                            (f.spacing, f.start_edge, b.vertical_spacing, b.start_edge)
                        };
                        let ends = |w: &frato_wall::Wall| {
                            let f = &w.framing;
                            (f.plate_height, f.bottom_plate, f.sill_thickness)
                        };
                        let here = |o: &&frato_wall::Opening| o.wall == wall.id;
                        let old = a.set.openings.iter().filter(here);
                        let new = b.set.openings.iter().filter(here);
                        let head = |w: &frato_wall::Wall| (w.height, w.framing.top_plates);
                        let all =
                            grid(p) != grid(wall) || head(p) != head(wall) || p.line != wall.line;
                        if all {
                            spaced.insert(format!("w{}", wall.id.0));
                        }
                        // A thicker plate changes the uprights, not the references on the plate itself.
                        let only_openings = !all && ends(p) == ends(wall);
                        if !only_openings || old.ne(new) {
                            counted.walls.insert(
                                format!("w{}", wall.id.0),
                                WallChange {
                                    plans: [a, b],
                                    only_openings,
                                },
                            );
                        }
                    }
                    if let Some(p) = a.wall(wall.id.0)
                        && (p.start, p.end, p.base) != (wall.start, wall.end, wall.base)
                    {
                        // Raised at its foot it takes its work along too.
                        let rigid = line::rigid(&[p.start, p.end], &[wall.start, wall.end]);
                        changed_lines.insert(format!("w{}", wall.id.0), rigid);
                    }
                }
            }
            (Recipe::Floor(a), Recipe::Floor(b)) => {
                if a.rules.spacing != b.rules.spacing {
                    spaced.insert(format!("f{}", b.number));
                }
                if a.corners != b.corners || a.along != b.along {
                    let rigid = a.corners != b.corners && line::rigid(&a.corners, &b.corners);
                    changed_lines.insert(format!("f{}", b.number), rigid);
                }
            }
            (Recipe::Roof(a), Recipe::Roof(b)) => {
                let key = format!("r{}", b.number);
                if a.rules.spacing != b.rules.spacing
                    || a.layers.gauge != b.layers.gauge
                    || a.layers.battens.spacing != b.layers.battens.spacing
                {
                    spaced.insert(key.clone());
                }
                if a.corners != b.corners || a.sides != b.sides {
                    let rigid = a.corners != b.corners && line::rigid(&a.corners, &b.corners);
                    changed_lines.insert(key.clone(), rigid);
                }
                if spaced.contains(&key)
                    || changed_lines.contains_key(&key)
                    || a.openings != b.openings
                    || a.dormers != b.dormers
                {
                    counted.laid.insert(key);
                }
            }
            _ => {}
        }
    }
    let turned = rows_by_place(&old.parts, &new.parts, &turned);
    follow(&turned, &mut old, &mut made);
    let mut renumbered = plates_by_place(&old.parts, &new.parts);
    if !counted.laid.is_empty() {
        follow_rafters(&old, &new, &counted, &made.deleted, &mut renumbered);
    }
    follow(&renumbered, &mut old, &mut made);
    let reset = change
        .reset
        .iter()
        .map(|key| in_new_layer(&in_new_layer(key, &turned), &renumbered));
    let reset: BTreeSet<String> = reset.collect();
    let known: BTreeSet<ElementId> = made.parts.values().copied().collect();
    let parts = made.parts.clone();
    let was = (!aged.is_empty()).then(|| doc.model.clone());
    let stationary = before
        .iter()
        .filter(|c| !is_moved(c.id) || matches!(c.recipe, Recipe::Walls(_)));
    let by_hand = ByHand {
        changed_lines,
        counted,
        stops: [
            Stops::of(&old, stationary.map(|own| &own.recipe)),
            Stops::of(&new, after.iter().map(|(_, plan)| &plan.recipe)),
        ],
        numbers: numbers_by_hand(doc),
        names: &doc.names,
        reset: &reset,
        by_rule: doc.element_screws.by_rule(),
    };
    let heads = at_the_cut(&doc.model, &known);
    let unchanged = doc.model.clone();
    let seats = super::gable_seats::existing(&made, &unchanged);
    let mut report = apply(&mut doc.model, &mut made, &old, &new, &by_hand)?;
    report.kept_rows = previous_rows
        .into_iter()
        .filter(|id| {
            doc.model
                .joint(*id)
                .is_some_and(|j| matches!(j.params, JointParams::Fastener(_)))
        })
        .collect();
    // Only now do we know both partners, including pieces that inherited a sawn timber's key.
    for (roof, ends) in bare {
        let newly_bare = ends
            .iter()
            .filter(|(key, pair)| {
                pair.iter().all(|part| made.parts.contains_key(part))
                    && !made.freed_joints.contains_key(*key)
                    && old
                        .bare_ends
                        .get(*key)
                        .is_none_or(|was| was.iter().any(|part| !parts.contains_key(part)))
            })
            .count();
        if newly_bare > 0 {
            new.notes.push(crate::trimmers::bare(newly_bare, roof));
        }
    }
    follow_the_cut(&mut doc.model, &heads)?;
    if !copying {
        say_other_lengths(&plates, &doc.model, notes);
    }
    if let Some(was) = was {
        let own = known.iter().chain(made.parts.values()).copied().collect();
        notes.extend(aged.say(&was, &doc.model, &made.parts, &own));
    }
    // A copy may have timbers that the original never had. Keep that note too.
    let said = copying.then_some(notes.len());
    notes.extend(partly::say(&counts));
    notes.extend(say_divided_anew(&redivided(
        &before, &after, &formers, &new,
    )));
    follow_elements(&mut doc.assemblies, (&old, &parts), (&new, &made.parts))?;
    for (id, plan) in &after {
        let was = before.iter().find(|construction| construction.id == *id);
        let joists = was.and_then(|was| Followed::of(&was.recipe, &plan.recipe, &old, &new));
        let Some(joists) = joists else { continue };
        let is_said = (left.as_mut()).is_some_and(|left| left.followed(&joists, notes));
        if !is_said {
            notes.push(joists.say());
        }
    }
    notes.extend(assumed(
        before.iter().map(|construction| &construction.recipe),
        after.iter().map(|(_, plan)| &plan.recipe),
    ));
    let drawn = doc.constructions.items.values();
    let others = drawn.clone().filter(|own| !touched.contains(&own.id));
    let uncut_before = uncut(drawn.map(|own| &own.recipe));
    let after_all = others
        .map(|own| &own.recipe)
        .chain(after.iter().map(|(_, plan)| &plan.recipe));
    let fresh = uncut(after_all)
        .into_iter()
        .filter(|own| !uncut_before.iter().any(|was| was.0 == own.0));
    let fresh: Vec<Message> = fresh.map(|own| own.1).collect();
    let guessed = after.iter().flat_map(|(_, plan)| plan.recipe.guessed());
    let guessed = guessed.filter(|name| !guessed_before.contains(name));
    notes.extend(say_guessed(&guessed.collect()));
    let unruled_now = unruled(after.iter().map(|(_, plan)| &plan.recipe));
    notes.extend(say_unruled(&unruled_before, &unruled_now));
    notes.append(&mut new.notes);
    let place = notes.len();
    say_kept_cuts(&doc.model, &report.cuts.kept, notes);
    say_lost_cuts(&doc.model, &report.cuts, notes, &mut doc.receipts);

    for id in &touched {
        doc.constructions.items.remove(id);
    }
    let shown = outlines.into_iter().zip(elements).zip(screws);
    let rebuilt = after.iter().map(|(id, _)| *id).collect();
    for ((id, plan), ((outlines, elements), screws)) in after.into_iter().zip(shown) {
        let construction = Construction {
            id,
            name: plan.name,
            made: made.only(|key| plan.recipe.unit_of(key).is_some()),
            recipe: plan.recipe,
            former: formers.remove(&id).unwrap_or_default(),
            supports: supports.remove(&id).unwrap_or_default(),
            outlines,
            elements,
            screws,
        };
        join_assemblies(doc, &construction, &known);
        doc.constructions.items.insert(id, Arc::new(construction));
    }
    super::gable_seats::fit(doc, &rebuilt, &seats)?;
    for old in &before {
        if let Some(new) = doc.constructions.items.get(&old.id) {
            reset_members(old, new, &unchanged, &doc.model, &mut doc.aids.replaced);
        }
    }
    go_with_starts(&before, doc);
    doc.element_screws.append(change.rows);
    let stay = go_with_pieces(&unchanged, doc)?;
    report.lost_joints.retain(|(id, ..)| !stay.contains(id));
    let mut lost = Vec::new();
    report.say(&mut lost, &mut doc.receipts);
    notes.splice(place..place, lost);
    keep_rows(&unchanged, doc, &stay, notes)?;
    fasten_new(&unchanged, before.iter().map(AsRef::as_ref), doc, notes);
    crate::pegs::peg_new(&unchanged, before.iter().map(AsRef::as_ref), doc, notes)?;
    notes.truncate(said.unwrap_or(notes.len()));
    notes.extend(changed_corners(&before, &unchanged, doc));
    notes.extend(fresh);
    Ok(())
}

/// The walls and floors that had elements of another version and are taken apart in another way now.
fn redivided(
    before: &[Arc<Construction>],
    after: &[(u64, Planned)],
    formers: &BTreeMap<u64, Former>,
    new: &Built,
) -> Vec<Message> {
    let new = by_unit(new.elements.clone());
    let mut names = Vec::new();
    for construction in before {
        if construction.aged_roof().is_some() {
            continue;
        }
        for (unit, was) in construction.former.elements() {
            let after = after.iter().find(|(_, plan)| {
                plan.recipe.kind() == construction.recipe.kind()
                    && plan.recipe.units().contains(unit)
            });
            let Some((id, plan)) = after else { continue };
            let stays = formers
                .get(id)
                .is_some_and(|former| former.elements().contains_key(unit));
            let is = new.get(unit).map_or(&[][..], Vec::as_slice);
            if !stays && is_divided_anew(was, is) {
                names.push(plan.recipe.unit_name(*unit));
            }
        }
    }
    names
}

/// New parts of a wall or roof go into the assembly that holds all its other parts.
fn join_assemblies(doc: &mut Doc, construction: &Construction, known: &BTreeSet<ElementId>) {
    if doc.assemblies.iter().next().is_none() {
        return;
    }
    let (owner, _) = doc.assemblies.owners();
    let mut units: BTreeMap<u32, (Vec<ElementId>, Vec<ElementId>)> = BTreeMap::new();
    for (unit, element) in construction.parts() {
        let (old, new) = units.entry(unit).or_default();
        if known.contains(&element) {
            old.push(element);
        } else if !owner.contains_key(&element) {
            new.push(element);
        }
    }
    for (old, new) in units.into_values() {
        let homes: BTreeSet<Option<&u64>> = old.iter().map(|element| owner.get(element)).collect();
        if let (Some(member), 1, Some(Some(_))) = (old.first(), homes.len(), homes.first()) {
            for element in new {
                doc.assemblies.join_owner(*member, element);
            }
        }
    }
}

/// What was left as the user made it, and what could not be.
#[derive(Debug, Default)]
struct Report {
    /// What the element is called and what of it, in both languages.
    kept: Vec<(String, Vec<(&'static str, &'static str)>)>,
    /// Posts that were moved by hand and stand where the recipe wants them again, as their girder is not over them now.
    put_back: Vec<String>,
    /// Timbers whose length was changed by hand and does not go with the new values.
    whole_again: Vec<String>,
    /// Timbers that were moved or deleted by hand and have new ones beside them, with the bay of these, in both languages.
    beside: BTreeSet<(usize, String, String)>,
    /// Parts that the recipe no longer has, with what somebody wrote on them or changed, in both languages.
    lost: Vec<(String, String)>,
    /// Which entries in the mixed list above name a cut.
    lost_cuts: Vec<(usize, JointId)>,
    /// The same of parts whose wall, roof, floor or stair is gone as a whole.
    deleted: Vec<(String, String)>,
    /// Joints made by hand that went with a part, the part, and what the other timbers lose.
    lost_joints: Vec<(JointId, String, Message)>,
    /// What is left of sawn timbers whose first piece was deleted, where joints of the recipe went.
    unheld: BTreeSet<String>,
    /// Joints changed by hand that the recipe no longer has: those that stay, and those that do not fit any more.
    freed_joints: Vec<JointId>,
    kept_rows: Vec<JointId>,
    unfit_joints: Vec<JointId>,
    /// Cuts made by hand at timbers that were worked out anew.
    cuts: Turned,
    /// Cuts still working on the old piece after a change of joint or jamb.
    stayed: Vec<(JointId, String)>,
    edge_notes: Vec<Message>,
    short_steps: Vec<(JointId, String)>,
}

/// `#1 Stud, #2 Stud, 4 more`, in both languages.
pub(crate) fn named(words: impl ExactSizeIterator<Item = (String, String)>) -> (String, String) {
    named_within(words, usize::MAX)
}

/// The same, but once the names have so many characters the rest is counted.
fn named_within(
    words: impl ExactSizeIterator<Item = (String, String)>,
    room: usize,
) -> (String, String) {
    named_counted(words, room).0
}

fn named_counted(
    words: impl ExactSizeIterator<Item = (String, String)>,
    room: usize,
) -> ((String, String), usize) {
    let count = words.len();
    let (mut en, mut de) = (Vec::new(), Vec::new());
    let mut length = 0_usize;
    for (own, eigene) in words.take(MOST_NAMED) {
        if length >= room {
            break;
        }
        length = length.saturating_add(own.chars().count().max(eigene.chars().count()));
        en.push(own);
        de.push(eigene);
    }
    let more = count.saturating_sub(en.len());
    if more > 0 {
        en.push(format!("{more} more"));
        de.push(format!("{more} {}", plural(more, "weiteres", "weitere")));
    }
    ((en.join(", "), de.join(", ")), count - more)
}

impl Report {
    fn say(&self, notes: &mut Vec<Message>, receipts: &mut crate::commands::Receipts) {
        notes.extend(self.edge_notes.iter().cloned());
        if !self.short_steps.is_empty() {
            let (en, de) = named(self.short_steps.iter().map(|(id, name)| {
                let text = format!("{id} ({name})");
                (text.clone(), text)
            }));
            notes.push(Message::new(
                format!("This piece is shorter than the step. Only part of it is cut: {en}"),
                format!(
                    "Dieses Stück ist kürzer als die Stufe. Sie wird nur zum Teil geschnitten: {de}"
                ),
            ));
        }
        if !self.stayed.is_empty() {
            let (en, de) = named(self.stayed.iter().map(|(id, name)| {
                (
                    format!("Joint {id} ({name})"),
                    format!("Verbindung {id} ({name})"),
                )
            }));
            notes.push(Message::new(
                format!("This plate now ends at a different place. Check the hand cut left on the same piece: {en}"),
                format!("Das Holz endet jetzt an einem anderen Anschluss. Der Handschnitt bleibt auf demselben Stück, bitte prüfen: {de}"),
            ));
        }
        if !self.kept.is_empty() {
            let (en, de) = named(self.kept.iter().map(|(name, what)| {
                let (en, de): (Vec<&str>, Vec<&str>) = what.iter().copied().unzip();
                (
                    format!("{name} ({})", en.join(", ")),
                    format!("{name} ({})", de.join(", ")),
                )
            }));
            notes.push(Message::new(
                format!("Changed by hand and left that way: {en}"),
                format!("Von Hand geändert und so gelassen: {de}"),
            ));
        }
        if !self.put_back.is_empty() {
            let (en, de) = named(
                self.put_back
                    .iter()
                    .map(|name| (name.clone(), name.clone())),
            );
            notes.push(Message::new(
                format!("Moved by hand, but no longer under the girder and therefore back where it needs posts: {en}"),
                format!("Von Hand verschoben, aber nicht mehr unter dem Unterzug und deshalb wieder dort, wo er Stützen braucht: {de}"),
            ));
        }
        if !self.whole_again.is_empty() {
            let names = self.whole_again.iter();
            let (en, de) = named(names.map(|name| (name.clone(), name.clone())));
            notes.push(Message::new(
                format!("The length changed by hand does not go with the new values and is dropped: {en}"),
                format!("Die von Hand geänderte Länge passt nicht zu den neuen Werten und entfällt: {de}"),
            ));
        }
        if !self.beside.is_empty() {
            let all = self.beside.iter();
            let all = all
                .map(|(bay, en, de)| (format!("bay {bay} at {en}"), format!("Feld {bay} an {de}")));
            let (en, de) = named(all);
            notes.push(Message::new(
                format!("New timbers go to where the wall wants the one beside them, but that was moved or deleted by hand: {en}"),
                format!("Neue Hölzer gehen dahin, wo die Wand das Holz daneben vorsieht, das aber von Hand verschoben oder gelöscht wurde: {de}"),
            ));
        }
        if !self.lost.is_empty() {
            let ((en, de), shown) = named_counted(self.lost.iter().cloned(), ROOM);
            notes.push(Message::new(
                format!("Changed by hand, but no longer needed and removed: {en}"),
                format!("Von Hand geändert, aber nicht mehr nötig und entfernt: {de}"),
            ));
            let cuts = self.lost_cuts.iter().filter(|(index, _)| *index < shown);
            receipts.named(notes, cuts.map(|(_, id)| *id));
        }
        if !self.deleted.is_empty() {
            let (en, de) = named_within(self.deleted.iter().cloned(), ROOM);
            notes.push(Message::new(
                format!("Changed by hand and deleted with the rest: {en}"),
                format!("Von Hand geändert und mit gelöscht: {de}"),
            ));
        }
        if !self.lost_joints.is_empty() {
            let (en, de) = named(self.lost_joints.iter().map(|(joint, element, loss)| {
                (
                    format!("{joint} (on {element}{})", loss.en),
                    format!("{joint} (an {element}{})", loss.de),
                )
            }));
            notes.push(Message::new(
                format!("Joints that went with their part: {en}"),
                format!("Verbindungen, die mit ihrem Holz entfallen sind: {de}"),
            ));
            let listed = self.lost_joints.iter().take(MOST_NAMED);
            receipts.named(notes, listed.map(|(id, ..)| *id));
        }
        if !self.unheld.is_empty() {
            let names = self.unheld.iter();
            let (en, de) = named(names.map(|name| (name.clone(), name.clone())));
            notes.push(Message::new(
                format!("What is left of a sawn timber lost joints by this change. Join it by hand: {en}"),
                format!("Der Rest eines zersägten Holzes hat durch diese Änderung Verbindungen verloren. Bitte von Hand verbinden: {de}"),
            ));
        }
        let listed =
            |joints: &[JointId]| named(joints.iter().map(|id| (id.to_string(), id.to_string())));
        if !self.kept_rows.is_empty() {
            let (en, de) = listed(&self.kept_rows);
            notes.push(Message::new(
                format!("Screw rows changed by hand keep their kind: {en}"),
                format!("Von Hand geänderte Schraubenreihen behalten ihre Verbindungsart: {de}"),
            ));
        }
        if !self.freed_joints.is_empty() {
            let (en, de) = listed(&self.freed_joints);
            notes.push(Message::new(
                format!("Joints changed by hand that stay, although no others are made there now: {en}"),
                format!("Von Hand geänderte Verbindungen, die bleiben, obwohl dort jetzt keine mehr gemacht werden: {de}"),
            ));
        }
        if !self.unfit_joints.is_empty() {
            let (en, de) = listed(&self.unfit_joints);
            notes.push(Message::new(
                format!("Joints changed by hand that no longer fit and were removed: {en}"),
                format!(
                    "Von Hand geänderte Verbindungen, die nicht mehr passen und entfernt sind: {de}"
                ),
            ));
            receipts.named(notes, self.unfit_joints.iter().take(MOST_NAMED).copied());
        }
    }
}

/// What `apply` has to know of what was done by hand, beside the parts themselves.
struct ByHand<'a> {
    changed_lines: BTreeMap<String, bool>,
    counted: Counted<'a>,
    stops: [Stops; 2],
    /// The numbers that somebody gave to parts, in words.
    numbers: BTreeMap<u64, Vec<Message>>,
    names: &'a Names,
    /// The keys of parts for which nothing done by hand counts any more.
    reset: &'a BTreeSet<String>,
    /// Rows of screws that a rule sets: they come again without a word.
    by_rule: BTreeSet<JointId>,
}

fn numbers_by_hand(doc: &Doc) -> BTreeMap<u64, Vec<Message>> {
    let purposes = [
        (PRODUCTION, "number by hand", "Nummer von Hand"),
        (ORDER, "order number by hand", "Bestellnummer von Hand"),
    ];
    let mut all: BTreeMap<u64, Vec<Message>> = BTreeMap::new();
    for (purpose, en, de) in purposes {
        for (id, number) in doc.given_numbers(purpose) {
            let words = Message::new(format!("{en}: {number}"), format!("{de}: {number}"));
            all.entry(id).or_default().push(words);
        }
    }
    all
}

/// Before version 8 a wall made holes only. Compare like with like when keeping handwork,
/// and do not turn an ordinary change of height into an order for pegs.
fn keep_empty_pins(
    model: &Model,
    was: &Construction,
    built: &mut Built,
    pinned: &BTreeSet<JointId>,
) {
    use frato_timber::FastenerKind;
    if !matches!(was.recipe, Recipe::Timberwall(_)) {
        return;
    }
    let empty = |id| {
        matches!(model.joint(id).map(|j| &j.params),
        Some(JointParams::Fastener(row)) if row.parts.kind == FastenerKind::Bore)
    };
    let all_empty = was
        .joints()
        .filter(|id| {
            matches!(
                model.joint(*id).map(|j| &j.params),
                Some(JointParams::Fastener(_))
            )
        })
        .all(empty)
        && was.joints().any(empty);
    built.joints.retain_mut(|joint| {
        let JointParams::Fastener(row) = &mut joint.params else {
            return true;
        };
        let Some(key) = joint.key.strip_suffix("/pin") else {
            return true;
        };
        if let Some(id) = was.made.joints.get(&joint.key) {
            if let Some(JointParams::Fastener(old)) = model.joint(*id).map(|j| &j.params)
                && old.parts.kind == FastenerKind::Bore
            {
                row.parts = old.parts.clone();
            }
        } else if was
            .made
            .joints
            .get(key)
            .is_some_and(|id| pinned.contains(id))
        {
            return false;
        } else if all_empty {
            row.parts.kind = FastenerKind::Bore;
        }
        true
    });
}

/// On the same line, how far the second timber lies inside the first.
fn overlap(a: &Element, b: &Element) -> f64 {
    let at = a.frame.point_to_local(b.frame.origin());
    if at.y.abs() > 0.001
        || at.z.abs() > 0.001
        || a.frame.x().distance(b.frame.x()) > 1e-9
        || a.frame.y().distance(b.frame.y()) > 1e-9
    {
        return 0.;
    }
    a.length().min(at.x + b.length()) - at.x.max(0.)
}

/// Check after merging: a hand length can stay on the first piece, or the piece
/// beyond a hand cut can still be there without a key of its own.
fn check_divisions(
    (unchanged, model): (&Model, &Model),
    made: &Made,
    old: &Built,
    divided: &[(&BuiltPart, ElementId)],
    mut kept: Vec<ElementId>,
) -> Result<(), CommandError> {
    if divided.is_empty() {
        return Ok(());
    }
    let owned: BTreeSet<_> = made.parts.values().copied().collect();
    let loose = model
        .elements()
        .filter(|(id, e)| e.section().is_some() && !owned.contains(id));
    kept.extend(loose.map(|(id, _)| id));
    for &(part, id) in divided {
        let unit = beginning(&part.key, 1);
        let Some((kind, number)) = unit.split_at_checked(1) else {
            continue;
        };
        let (en, de) = match kind {
            "w" => ("Wall", "Wand"),
            "f" => ("Floor", "Decke"),
            // A batten kept by hand must not hold up every later change of the whole roof.
            "r" if part.key.contains("/rafter/") => ("Roof", "Dach"),
            _ => continue,
        };
        let Some(piece) = model.element(id) else {
            continue;
        };
        // What lay double before the change does not hold it up.
        let before = |other: ElementId| {
            let was = unchanged.element(other).into_iter();
            let all = was.flat_map(|was| {
                let others = unchanged.elements().filter(move |(id, _)| *id != other);
                others.map(|(_, e)| overlap(was, e))
            });
            all.fold(0., f64::max)
        };
        let Some(&other) = kept.iter().find(|&&other| {
            let now = model.element(other).map_or(0., |e| overlap(piece, e));
            other != id && now > 0.001 && now > before(other) + 0.001
        }) else {
            continue;
        };
        if old.parts.iter().any(|p| {
            beginning(&p.key, 1) == unit
                && p.element.section().is_some()
                && overlap(&p.element, piece) > 0.001
                && p.element.length() > part.element.length() + 0.001
        }) {
            let name = model.called(other);
            return Err(if owned.contains(&other) {
                refused(
                    format!(
                        "{en} {number}: {name} was changed by hand and would lie double here. First `resetparts {other}`, then try again."
                    ),
                    format!(
                        "{de} {number}: {name} ist von Hand geändert und läge hier doppelt. Erst `rücksetzen {other}`, dann noch einmal."
                    ),
                )
            } else {
                refused(
                    format!(
                        "{en} {number}: {name} is a loose piece and would lie double here. First `weld` it to the rest or delete it, then try again."
                    ),
                    format!(
                        "{de} {number}: {name} ist ein loses Stück und läge hier doppelt. Erst mit dem Rest `verschweißen` oder löschen, dann noch einmal."
                    ),
                )
            });
        }
    }
    Ok(())
}

/// What became of a single piece of work on its line.
fn edge_note(next: &Joint, name: &str, note: line::EdgeNote) -> Message {
    use line::EdgeNote::*;
    let (en, de) = match note {
        Freed => ("Stop gone; end stays.", "Anschlag weg, Ende bleibt."),
        Off => (
            "No single piece holds it; cut waits.",
            "Passt in kein Stück; Schnitt wartet.",
        ),
        Part => ("Only one piece is cut.", "Nur ein Stück wird bearbeitet."),
    };
    let n = next.id;
    let (work, art) = if matches!(next.bound, Some(frato_timber::Binding::Single { .. })) {
        let (work, art) = match &next.params {
            JointParams::Recess(_) => ("Notch", "Aussparung"),
            JointParams::Fastener(p) if p.parts.kind == frato_timber::FastenerKind::Screw => {
                ("Screw", "Schraube")
            }
            _ => ("Bore", "Bohrung"),
        };
        (format!("{work} {}", n.0), format!("{art} {}", n.0))
    } else {
        (format!("Joint {n}"), format!("Verbindung {n}"))
    };
    Message::new(
        format!("{work} ({name}): {en}"),
        format!("{art} ({name}): {de}"),
    )
}

struct WallChange<'a> {
    plans: [&'a crate::wall_plan::WallPlan; 2],
    only_openings: bool,
}

/// The units whose rows are found by their number.
#[derive(Default)]
struct Counted<'a> {
    /// All rows of these: the spacing changed, or the head of a wall.
    spaced: BTreeSet<String>,
    /// Studs and battens can change ends even when the wall keeps its height.
    walls: HashMap<String, WallChange<'a>>,
    /// Of these roofs the battens: the level ones by their course, the others by what they lie on.
    laid: BTreeSet<String>,
}

impl Counted<'_> {
    fn has(&self, key: &str) -> bool {
        let unit = beginning(key, 1);
        self.spaced.contains(unit)
            || self.walls.contains_key(unit) && !plate(key)
            || self.laid.contains(unit) && (lies_on_rafters(key) || key.contains("/trimmer-"))
    }
}

/// A batten of the covering. Those in the walls of a dormer are counted as in any wall.
fn lies_on_rafters(key: &str) -> bool {
    let mut levels = key.split('/');
    let is_roof = levels.next().is_some_and(|unit| unit.starts_with('r'));
    let is_wall = levels.nth(1).is_some_and(|level| level.starts_with('w'));
    let name = key.rsplit('/').next();
    is_roof && !is_wall && name.is_some_and(|name| name.starts_with("batten"))
}

/// The rows that are counted from another line now, by their unit, each with half a spacing. The upright
/// battens of a wall have a grid of their own.
fn counted_anew(was: &Recipe, is: &Recipe) -> BTreeMap<String, f64> {
    let mut units = BTreeMap::new();
    match (was, is) {
        (Recipe::Walls(a), Recipe::Walls(b)) => {
            for wall in &b.set.walls {
                let Some(old) = a.wall(wall.id.0) else {
                    continue;
                };
                let (a, b) = (&old.framing, &wall.framing);
                if a.start_edge != b.start_edge {
                    let most = a.spacing.max(b.spacing);
                    units.insert(format!("w{}", wall.id.0), most * 0.5);
                }
                let (a, b) = (&old.battens, &wall.battens);
                if a.start_edge != b.start_edge {
                    let most = a.vertical_spacing.max(b.vertical_spacing);
                    units.insert(format!("w{}/batten", wall.id.0), most * 0.5);
                }
            }
        }
        (Recipe::Floor(a), Recipe::Floor(b)) => {
            use frato_floor::{GridStart, Spacing};
            let grid = |spacing: Spacing| match spacing {
                Spacing::Grid { distance, from } => (distance, from),
                Spacing::Even { largest } => (largest, GridStart::First),
            };
            let ((old, from), (new, to)) = (grid(a.rules.spacing), grid(b.rules.spacing));
            if from != to {
                units.insert(format!("f{}", b.number), old.max(new) * 0.5);
            }
        }
        (Recipe::Roof(a), Recipe::Roof(b)) => {
            use frato_roof::{Spacing, StartEdge};
            let grid = |spacing: Spacing| match spacing {
                Spacing::Fixed { distance, from } => (distance, from),
                Spacing::Even { largest } => (largest, StartEdge::Left),
            };
            let ((old, from), (new, to)) = (grid(a.rules.spacing), grid(b.rules.spacing));
            if from != to {
                units.insert(format!("r{}", b.number), old.max(new) * 0.5);
            }
        }
        _ => {}
    }
    units
}

/// Counted from another line, a number says nothing about the timber: each row goes on in the nearest one
/// within reach, one in one, and on the way back the same two belong together. One without a successor is gone.
fn rows_by_place(
    old: &[BuiltPart],
    new: &[BuiltPart],
    reach: &BTreeMap<String, f64>,
) -> HashMap<String, Option<String>> {
    type Rows<'a> = BTreeMap<(&'a str, i64), BTreeMap<&'a str, (i64, Vec<&'a BuiltPart>)>>;
    // Only in the grid that begins elsewhere now. In the others the number still tells.
    let most = |p: &BuiltPart| {
        let unit = beginning(&p.key, 1);
        let name = p.key.rsplit('/').next()?;
        if unit.starts_with('w') && name.starts_with("batten") {
            return reach.get(&format!("{unit}/batten")).copied();
        }
        reach.get(unit).copied()
    };
    fn rows<'a>(parts: &'a [BuiltPart], counts: impl Fn(&BuiltPart) -> bool) -> Rows<'a> {
        let mut rows = Rows::new();
        for p in parts {
            // The battens of a roof go with what they lie on.
            let is_laid = p.key.starts_with('r') && !p.key.contains("/rafter/");
            let counts = !plate(&p.key) && !is_laid && counts(p);
            let Some((group, number, kind)) = cut_line(p, true).filter(|_| counts) else {
                continue;
            };
            if kind < -1 {
                continue;
            }
            // Across the rows alone: a deeper joist or another pitch is no way to go.
            let (at, _) = line::across(&p.element);
            let row = rows.entry((group, kind)).or_default().entry(number);
            row.or_insert((at, Vec::new())).1.push(p);
        }
        rows
    }
    let mut moved = HashMap::new();
    if reach.is_empty() {
        return moved;
    }
    let after = rows(new, |p| most(p).is_some());
    for (group, was) in rows(old, |p| most(p).is_some()) {
        let first = was.values().next().and_then(|(_, pieces)| pieces.first());
        let (Some(now), Some(most)) = (after.get(&group), first.and_then(|p| most(p))) else {
            continue;
        };
        let mut near = Vec::new();
        for (a, (p, _)) in &was {
            for (b, (q, _)) in now {
                // In hundredths. Of two equally near the choice is the same from both sides.
                let apart = ((p - q).abs() + 5) / 10;
                if apart as f64 <= most * 100. + 1. {
                    near.push((apart, p + q, *a, *b));
                }
            }
        }
        near.sort_unstable();
        let (mut pairs, mut taken) = (BTreeMap::new(), BTreeSet::new());
        for (.., a, b) in near {
            if !pairs.contains_key(a) && taken.insert(b) {
                pairs.insert(a, b);
            }
        }
        for (number, (_, pieces)) in &was {
            let to = pairs.get(number).copied();
            if to == Some(*number) {
                continue;
            }
            let next = to.and_then(|to| now.get(to)).map(|(_, next)| next);
            for (i, p) in pieces.iter().enumerate() {
                let key = match (to, next) {
                    (Some(_), Some(next)) if next.len() == pieces.len() => {
                        next.get(i).map(|p| p.key.clone())
                    }
                    // Keep what follows the number: the line finds the piece.
                    (Some(to), _) => p
                        .key
                        .rsplit_once(number)
                        .map(|(a, b)| format!("{a}{to}{b}")),
                    _ => None,
                };
                moved.insert(p.key.clone(), key);
            }
        }
    }
    moved
}

// A counter batten is numbered among *all* rows, including short ones at
// openings. Only the supporting rafter knows its number in the spacing.
// Match within one roof side and layer. A trimmer has a name of its own: the
// batten on it goes with its opening. Keep any others by place.
fn follow_rafters(
    old: &Built,
    new: &Built,
    counted: &Counted,
    deleted: &BTreeSet<String>,
    moved: &mut HashMap<String, Option<String>>,
) {
    fn courses<'a>(built: &'a Built, laid: &BTreeSet<String>) -> Lines<'a> {
        let here = || {
            built
                .parts
                .iter()
                .filter(|p| laid.contains(beginning(&p.key, 1)))
        };
        let (mut rafters, mut trimmers) = (BTreeMap::new(), BTreeMap::new());
        for p in here() {
            let at = line::across(&p.element).0;
            if let Some((side, row)) = p.key.split_once("/rafter/") {
                rafters.insert((side, at), beginning(row, 1));
            } else if let Some((opening, name)) = p.key.rsplit_once('/')
                && (name.starts_with("trimmer-") || name.starts_with("side-"))
                && let Some((side, _)) = opening.rsplit_once('/')
                && let Some(own) = p.key.get(side.len() + 1..)
            {
                trimmers.insert((side, at), own);
            }
        }
        let mut battens = BTreeMap::new();
        for p in here() {
            let Some((layer, _)) = p.key.rsplit_once('/') else {
                continue;
            };
            if !lies_on_rafters(&p.key) || p.element.frame.x().z.abs() < 1e-8 {
                continue;
            }
            // The element (j1, m2, ...) can change when a rafter
            // crosses a joint. Keep just the roof side and layer.
            let dormer = layer.split('/').nth(1).is_some_and(|s| s.starts_with('d'));
            let layer = beginning(layer, if dormer { 4 } else { 3 });
            let (at, _) = line::across(&p.element);
            battens.entry((layer, at)).or_insert_with(Vec::new).push(p);
        }
        let mut rows = Lines::new();
        for (&(layer, at), pieces) in &battens {
            let Some((side, _)) = layer.rsplit_once('/') else {
                continue;
            };
            // A trimmer less than one batten width away can share a
            // batten with this rafter (RoofLayers::share_battens). Its
            // centre can then lie anywhere between the two. Do not guess
            // where two numbered supports or two courses are possible.
            let shared = || {
                let (_, width) = line::across(&pieces.first()?.element);
                let mut near = rafters.range((side, at - width)..=(side, at + width));
                let (&(_, centre), &number) = near.next()?;
                let mut strips = battens.range((layer, centre - width)..=(layer, centre + width));
                (near.next().is_none() && strips.nth(1).is_none()).then_some(number)
            };
            let number = rafters.get(&(side, at)).copied().or_else(shared);
            let number = number.or_else(|| trimmers.get(&(side, at)).copied());
            let row = number.map_or((layer, "", at), |n| (layer, n, 0));
            rows.insert(row, pieces.clone());
        }
        rows
    }
    // When the rafter disappears its old batten number can be taken
    // by the verge. Keep a deletion under its support in the same layer
    // until that rafter returns. Never park actual work this way.
    let absent = |(layer, number, _): (&str, &str, i64), p: &BuiltPart| {
        let suffix = p.key.strip_prefix(beginning_batten(&p.key))?;
        let is_rafter = !number.is_empty() && !number.contains('/');
        is_rafter.then(|| format!("{layer}/on-{number}{suffix}"))
    };
    let (was, rows) = (courses(old, &counted.laid), courses(new, &counted.laid));
    // With nothing known under it a batten keeps its number while the spacing is the same.
    let loose = rows
        .iter()
        .filter(|(row, _)| row.1.is_empty() && !was.contains_key(*row));
    let loose: BTreeSet<&str> = loose
        .filter_map(|(_, parts)| Some(beginning_batten(&parts.first()?.key)))
        .filter(|key| !counted.spaced.contains(beginning(key, 1)))
        .collect();
    if !deleted.is_empty() {
        for (&row, parts) in &rows {
            for p in parts {
                if let Some(key) = absent(row, p).filter(|k| deleted.contains(k)) {
                    moved.insert(key, Some(p.key.clone()));
                }
            }
        }
    }
    for (row, parts) in was {
        let first =
            |parts: &Vec<&'_ BuiltPart>| Some(beginning_batten(&parts.first()?.key).to_owned());
        let to = rows.get(&row).and_then(first).or_else(|| {
            first(&parts).filter(|own| row.1.is_empty() && loose.contains(own.as_str()))
        });
        for p in parts {
            // Keep the old piece suffix even if the opening now misses
            // this rafter. The line still needs it to bring the work back.
            let prefix = beginning_batten(&p.key);
            let key = if to.is_none() && deleted.contains(&p.key) {
                absent(row, p)
            } else {
                to.as_ref()
                    .and_then(|to| Some(format!("{to}{}", p.key.strip_prefix(prefix)?)))
            };
            if key.as_deref() != Some(&p.key) {
                moved.insert(p.key.clone(), key);
            }
        }
    }
}

fn beginning_batten(key: &str) -> &str {
    match key.rsplit_once('-') {
        Some((base, suffix)) if !suffix.contains('/') => base,
        _ => key,
    }
}

// The suffix counts pieces, not openings. Keep the span of a joist, the
// course of a batten and the layer and height of a plate in the line key.
fn cut_line(p: &BuiltPart, spaced: bool) -> Option<(&str, &str, i64)> {
    let key = p.key.as_str();
    let (base, name) = key.rsplit_once('/')?;
    if plate(key) {
        let row = name.strip_prefix("top-plate").unwrap_or("bottom");
        return Some((beginning(key, 2), row.split(['.', '-']).next()?, 0));
    }
    if spaced && key.starts_with('w') {
        let number = name
            .strip_prefix("stud")
            .or_else(|| name.strip_prefix("above"))
            .or_else(|| name.strip_prefix("below"));
        // Top plates in the same layer also have plain numbers.
        if let Some(number) = number {
            return Some((beginning(key, 2), number, -1));
        }
        // The other uprights keep their names: at ends, corners and jambs.
        let row = beginning_batten(name);
        let batten = name.starts_with("batten-");
        let counts = batten && row.ends_with(|c: char| c.is_ascii_digit());
        let upright = p.element.section().is_some() && p.element.frame.x().z.abs() > 0.999;
        let row = if batten { row } else { name };
        return (upright || batten).then_some((base, row, if upright && counts { -1 } else { -2 }));
    }
    if let Some((roof, row)) = key.split_once("/rafter/") {
        return Some((roof, beginning(row, 1), 0));
    }
    // A second roof opening can split a trimmer just as it splits a rafter.
    if spaced && key.starts_with('r') && name.starts_with("trimmer-") {
        return Some((base, name.split('+').next()?, -2));
    }
    if key.starts_with('r') && name.starts_with("batten") {
        if spaced {
            return Some((base, beginning_batten(name), 0));
        }
        // A trimmer adds rows before this one. Match across the course, not by number.
        let f = &p.element.frame;
        let across = f.y().dot(f.origin());
        return Some((base, "batten", (across * 1000.).round() as i64));
    }
    if !key.starts_with('f') || !name.starts_with("joist") {
        return None;
    }
    // Only a number counts pieces. `joist-left` and `joist-right` lie side by side at an element joint or a wall:
    // like the uprights at an end or a jamb they keep their names in another grid.
    let name = name.split('+').next()?;
    let row = match name.rsplit_once('-') {
        Some((row, piece)) if piece.parse::<u32>().is_ok() => row,
        _ => name,
    };
    Some((base, row, if row.contains('-') { -2 } else { 0 }))
}

type Lines<'a> = HashMap<(&'a str, &'a str, i64), Vec<&'a BuiltPart>>;

fn cut_lines<'a>(built: &'a Built, counted: &Counted) -> Lines<'a> {
    let mut lines = Lines::new();
    for p in &built.parts {
        if let Some(line) = cut_line(p, counted.has(&p.key)) {
            lines.entry(line).or_default().push(p);
        }
    }
    for parts in lines.values_mut() {
        let at = |p: &BuiltPart| p.element.frame.x().dot(p.element.frame.origin());
        parts.sort_by(|a, b| at(a).total_cmp(&at(b)));
    }
    lines
}

pub(crate) fn edges(
    doc: &Doc,
    ids: impl Iterator<Item = JointId>,
    check: bool,
    named: Option<frato_timber::End>,
) -> BTreeMap<JointId, frato_timber::Binding> {
    let mut wanted: HashMap<_, Vec<_>> = HashMap::new();
    for j in ids.filter_map(|id| doc.model.joint(id)) {
        if j.on_line()
            && let Some(id) = j.carrier()
        {
            wanted.entry(id).or_default().push(j);
        }
    }
    let mut found = BTreeMap::new();
    for own in doc.constructions.iter() {
        if wanted.is_empty() || !own.parts().any(|(_, id)| wanted.contains_key(&id)) {
            continue;
        }
        let Ok(built) = own.built() else { continue };
        let stops = Stops::of(&built, std::iter::once(&own.recipe));
        for row in cut_lines(&built, &Counted::default()).values() {
            let Some(line) = stops.line(row) else {
                continue;
            };
            for (i, p) in row.iter().enumerate() {
                if let Some(list) = own.part(&p.key).and_then(|id| wanted.get(&id)) {
                    for j in list {
                        if (!check || j.bound.as_ref().is_some_and(|b| line.missing(b)))
                            && let Some(bound) = line.binding(i, j, &doc.model, named)
                        {
                            found.insert(j.id, bound);
                        }
                    }
                }
            }
        }
    }
    found
}

pub(crate) fn tie(
    doc: &mut Doc,
    ids: impl Iterator<Item = JointId>,
    named: Option<frato_timber::End>,
) {
    for (id, bound) in edges(doc, ids, false, named) {
        let rests = |doc: &Doc| doc.model.joint(id).is_some_and(|j| j.rests(&doc.model));
        let rested = rests(doc);
        doc.model.set_bound(id, Some(bound));
        // A stop holds work that is there. It must not put off what the saw cuts without it.
        if !rested && rests(doc) {
            doc.model.set_bound(id, None);
        }
    }
}

/// Brings the model from what `old` made to what `new` makes.
fn apply(
    model: &mut Model,
    made: &mut Made,
    old: &Built,
    new: &Built,
    by_hand: &ByHand,
) -> Result<Report, CommandError> {
    let reset = by_hand.reset;
    let mut report = Report::default();
    let was: HashMap<&str, &BuiltPart> = old.parts.iter().map(|p| (p.key.as_str(), p)).collect();
    let before = made.parts.clone();
    let mut unchanged = model.clone();

    // Joints the recipe no longer has go first, so that nobody misses them with their parts.
    let wanted: BTreeSet<&str> = new.joints.iter().map(|j| j.key.as_str()).collect();
    let generated: BTreeSet<_> = made.joints.values().copied().collect();
    let was_laid = laid(model, made, old)?;
    let edited = edited_joints(model, made, old, &was_laid, reset);
    let (mut gone, mut left) = (Vec::new(), BTreeMap::new());
    made.joints.retain(|key, id| {
        let stays = wanted.contains(key.as_str());
        if !stays && edited.contains(id) {
            left.insert(*id, key.clone());
        } else if !stays && model.joint(*id).is_some() {
            gone.push(*id);
        }
        stays
    });
    for id in gone {
        model.remove_joint(id).map_err(model_error)?;
    }

    let wanted: BTreeSet<&str> = new.parts.iter().map(|p| p.key.as_str()).collect();
    let units: BTreeSet<&str> = wanted.iter().map(|key| beginning(key, 1)).collect();
    let mut lost_joints: Vec<(Joint, String)> = Vec::new();
    let mut reduced_bores: BTreeMap<JointId, Vec<ElementId>> = BTreeMap::new();
    let own: BTreeSet<JointId> = made.joints.values().copied().collect();
    let vanished = before
        .iter()
        .filter(|(key, _)| !wanted.contains(key.as_str()));
    for (key, id) in vanished {
        made.parts.remove(key);
        let name = model.called(*id);
        let gone = model.remove_element(*id).map_err(model_error)?;
        let was = was.get(key.as_str());
        let is_own =
            |id: &JointId| own.contains(id) && !edited.contains(id) || by_hand.by_rule.contains(id);
        // A bore through several timbers survives the loss of one
        // number. Collect its missing timbers for one notice below.
        if by_hand.counted.has(key.strip_prefix(GONE).unwrap_or(key)) {
            for j in &gone.reduced {
                if j.on_line() && !is_own(&j.id) && j.pieces.is_empty() {
                    reduced_bores.entry(j.id).or_default().push(*id);
                }
            }
        }
        // One of the recipe is made anew, with the timbers that it has now.
        let reduced = gone.reduced.into_iter();
        let remade: Vec<Joint> = reduced.filter(|joint| own.contains(&joint.id)).collect();
        for joint in &remade {
            model.remove_joint(joint.id).map_err(model_error)?;
        }
        let joints = gone.joints.into_iter().chain(remade);
        let joints = joints.filter(|joint| !is_own(&joint.id));
        lost_joints.extend(joints.map(|joint| (joint, name.clone())));
        let title = |key: &str| by_hand.names.field_title(key);
        let mut lost = was.map_or_else(Vec::new, |was| on_it(was, &gone.element, title));
        lost.extend(by_hand.numbers.get(&id.0).into_iter().flatten().cloned());
        if !lost.is_empty() {
            let (en, de) = named(lost.into_iter().map(|what| (what.en, what.de)));
            let lost = (format!("{name} ({en})"), format!("{name} ({de})"));
            // The key of a part whose layer went still names its wall, floor or roof.
            let own = key.strip_prefix(GONE).unwrap_or(key);
            if units.contains(beginning(own, 1)) {
                report.lost.push(lost);
            } else {
                report.deleted.push(lost);
            }
        }
    }

    let mut moved: BTreeSet<&str> = BTreeSet::new();
    let mut resized_plates = BTreeMap::new();
    let mut divided = Vec::new();
    let mut kept_timbers = Vec::new();
    for part in &new.parts {
        let is_reset = reset.contains(&part.key);
        let Some(id) = made.parts.get(&part.key).copied() else {
            if is_reset {
                made.deleted.remove(&part.key);
            }
            if !made.deleted.contains(&part.key) {
                let element = part.element.clone();
                let id = model.add_element(element).map_err(model_error)?;
                made.parts.insert(part.key.clone(), id);
                if part.element.section().is_some() {
                    divided.push((part, id));
                }
            }
            continue;
        };
        let Some(is) = model.element(id) else {
            continue;
        };
        let was = was.get(part.key.as_str()).filter(|_| !is_reset);
        let (mut next, mut kept) = match was {
            Some(was) => merged(was, is, part).map_err(geometry_error)?,
            None => (as_wanted(is, &part.element), Vec::new()),
        };
        if let Some(was) = was.filter(|_| new.bays.is_some())
            && keep_difference(&was.element, is, &part.element, (&mut next, &mut kept))
        {
            report.whole_again.push(model.called(id));
        }
        if kept.contains(&PLACE) && lost_its_girder(&part.key, (is, old), (&next, new)) {
            next.frame = part.element.frame;
            kept.retain(|what| *what != PLACE);
            report.put_back.push(model.called(id));
        }
        if next.section().is_some() {
            if is_another(&next, &part.element) {
                kept_timbers.push(id);
            }
            if was
                .is_some_and(|p| overlap(&p.element, &part.element) < part.element.length() - 0.001)
            {
                divided.push((part, id));
            }
        }
        if !kept.is_empty() {
            if kept.contains(&PLACE) {
                moved.insert(&part.key);
            }
            report.kept.push((model.called(id), kept));
        }
        if next != *is {
            // Only a surviving plate of a wall (w1/l0/bottom-plate0, w1/g0/top-plate1.2, ...).
            // A dormer belongs to the roof, and a reset is not a change of length by the wall.
            let [old_stops, new_stops] = &by_hand.stops;
            if let Some(old) = was
                && plate(&part.key)
                && (next.length() - is.length()).abs() > 1e-6
                && let Some(same) = old_stops.same(old, new_stops, part)
            {
                resized_plates.insert(id, same);
            }
            model.replace_element(id, next).map_err(model_error)?;
        }
    }
    check_divisions((&unchanged, model), made, old, &divided, kept_timbers)?;
    let changed = apply_joints(
        model,
        made,
        (&before, &was_laid),
        old,
        new,
        reset,
        &mut report.unheld,
    )?;
    follow_joints(model, made, new, &unchanged, changed)?;
    let own: BTreeSet<JointId> = made.joints.values().copied().collect();
    report.beside = beside(model, made, new, &before, &moved);
    // Those of them that are nobody's now are joints like any other, if they fit.
    // The line of the wall under each timber of a roof.
    let lines: BTreeMap<ElementId, [Frame; 2]> = {
        // `r1/…`, but not `rl1/…` of a railing.
        let is_roof = |key: &str| {
            let number = key.strip_prefix('r');
            number.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        };
        let roofs = new.parts.iter().filter(|part| is_roof(&part.key));
        let lines = roofs.filter_map(|part| {
            let was = was.get(part.key.as_str())?;
            Some((*made.parts.get(&part.key)?, [was.anchor, part.anchor]))
        });
        lines.collect()
    };
    // Only the cut belonging to the missing stop goes, never the timber beyond it.
    let rows = std::cell::LazyCell::new(|| {
        (
            cut_lines(old, &by_hand.counted),
            cut_lines(new, &by_hand.counted),
        )
    });
    let by_roof = |id: &JointId| own.contains(id) || edited.contains(id);
    // Work from the old cut, after all new pieces exist. Never move a transferred cut
    // a second time with the end of the piece it has just reached.
    let old_keys = std::cell::LazyCell::new(|| {
        before
            .iter()
            .map(|(k, id)| (*id, k.as_str()))
            .collect::<BTreeMap<_, _>>()
    });
    let mut handled = BTreeSet::new();
    let mut carried = Vec::new();
    let mut grooves = Vec::new();
    let hand = |j: &&Joint| !by_roof(&j.id) && !generated.contains(&j.id);
    let mut changed = |joint: &Joint| {
        let id = joint.carrier()?;
        let key = *old_keys.get(&id)?;
        let skip = reset.contains(key) && !joint.tied();
        if !joint.pieces.is_empty() || skip || by_hand.by_rule.contains(&joint.id) {
            return None;
        }
        let [old_stops, new_stops] = &by_hand.stops;
        let spaced = by_hand.counted.has(key);
        let row = cut_line(was.get(key)?, spaced)?;
        let (a, b) = (rows.0.get(&row)?, rows.1.get(&row)?);
        let divided = a.len() > 1 || b.len() > 1;
        // A bore in an older drawing already has its place in the wood. The piece
        // that keeps the old number need not be the one that still holds that place.
        // A change of grid has its own rule, notably on a course of roof battens.
        let wall = by_hand.counted.walls.get(beginning(key, 1));
        let bore = (!spaced || wall.is_some_and(|w| w.only_openings))
            && matches!(&joint.params, JointParams::Drilling(p)
                if p.elements.len() == 1 && p.anchor.is_some());
        // Borrow the reference for this transfer alone, without adding one to the drawing.
        let changed_row = spaced && (divided || !made.parts.contains_key(key));
        let temporary = (changed_row || bore)
            && joint.bound.is_none()
            && joint.on_line()
            && line::reference(&joint.params, &unchanged).is_none();
        let carry = temporary || joint.tied() || (divided && joint.divided_roof(&unchanged));
        // A missing piece must neither receive work nor prevent the surviving pieces moving it.
        let (old_parts, new_parts);
        let (a, b) = if carry {
            old_parts = a
                .iter()
                .copied()
                .filter(|p| before.contains_key(&p.key))
                .collect::<Vec<_>>();
            new_parts = b
                .iter()
                .copied()
                .filter(|p| made.parts.contains_key(&p.key))
                .collect::<Vec<_>>();
            (&old_parts, &new_parts)
        } else {
            (a, b)
        };
        let i = a.iter().position(|p| p.key == key)?;
        let step = if let JointParams::Recess(p) = &joint.params {
            Some(p)
        } else {
            None
        };
        let change = by_hand.changed_lines.get(beginning(key, 1)).copied();
        let mut old_line = old_stops.line(a)?;
        let mut new_line = new_stops.line(b)?;
        // A stud names its window in its key. A batten only numbers the pieces in order.
        if row.1.starts_with("batten-")
            && let Some(WallChange {
                plans: [was, now], ..
            }) = wall
        {
            for (plan, parts, line) in [(was, a, &mut old_line), (now, b, &mut new_line)] {
                let part = parts.first()?;
                let (wall, layer) = plan.layer_of(&part.key)?;
                let here = plan.set.openings.iter().filter(|o| o.wall == wall.id);
                let openings = here.map(|o| {
                    let reach = o.reaches.get(layer).copied().unwrap_or_default();
                    let x = [o.position + reach.start, o.position + o.width - reach.end];
                    let z = [o.sill + reach.bottom, o.sill + o.height - reach.top];
                    (o.id.0, x, z)
                });
                line.at_openings(&part.anchor, openings);
            }
        }
        let old = unchanged.element(id)?;
        let replaced =
            wall.is_some_and(|w| w.only_openings) && !made.parts.contains_key(key) && !plate(key);
        // A jamb can push just one piece off the grid. Check the actual
        // successor, not the first piece or the number of the row.
        let successor = |target| {
            let new = model.element(target)?;
            if replaced && line::across(old).0 != line::across(new).0 {
                return None;
            }
            Some(new)
        };
        // A lone stub above a door is not the stud the opening took out.
        // Only transfer work it holds; otherwise the loss is named with the old stud.
        if replaced
            && let [piece] = new_line.pieces.as_slice()
            && piece.start.is_some()
            && !joint.fits_on(old, piece.blank)
        {
            return None;
        }
        // A moved header is still the same stop. Leave the old anchor alone
        // unless its piece has gone or another stop has taken an end.
        if temporary
            && bore
            && let Some(j) = b.iter().position(|p| p.key == key)
            && old_line.pair(i) == new_line.pair(j)
        {
            return None;
        }
        if carry {
            for (p, q) in old_line.pieces.iter_mut().zip(a) {
                p.timber = unchanged.element(*before.get(&q.key)?)?;
            }
            for (p, q) in new_line.pieces.iter_mut().zip(b) {
                p.timber = model.element(*made.parts.get(&q.key)?)?;
            }
            let roof = || {
                let old = *before.get(&a.last()?.key)?;
                let is = *made.parts.get(&b.last()?.key)?;
                Some([
                    a.first()?.anchor.origin().truncate(),
                    unchanged.ridge_in_plan(old, |id| generated.contains(&id))?,
                    model.ridge_in_plan(is, |id| own.contains(&id))?,
                ])
            };
            let mut work;
            let source = if temporary && !bore {
                work = joint.clone();
                work.bound = old_line.binding(i, joint, &unchanged, None);
                &work
            } else {
                joint
            };
            let (j, mut next, note) = old_line.carry(source, i, &new_line, change, roof)?;
            // One that waits needs the reference: without it the saw would cut what is within reach.
            if temporary && !matches!(note, Some(line::EdgeNote::Off)) {
                next.bound = None;
            }
            let target = *made.parts.get(&b.get(j)?.key)?;
            successor(target)?;
            next.params = next.params.remapped(&|e| if e == id { target } else { e });
            let stays = |e: &ElementId| model.element(*e).is_some();
            match &mut next.params {
                JointParams::Drilling(p) => p.elements.retain(stays),
                JointParams::Fastener(p) => {
                    p.elements.retain(stays);
                    // When a line splits again, put back the holes on both sides of the gap.
                    if p.parts.kind == frato_timber::FastenerKind::Bore
                        && (p.axes.count > 1 || p.axes.rows > 1)
                        && (a.len() > 1 || b.len() > 1)
                    {
                        let parts: Vec<_> = b
                            .iter()
                            .filter_map(|q| made.parts.get(&q.key).copied())
                            .collect();
                        if p.elements.iter().all(|e| parts.contains(e)) {
                            let axes = p.world_axes(model)?;
                            **p = frato_timber::fastener::refit(model, p, &axes, &parts);
                        }
                    }
                }
                _ => {}
            }
            if let Some(note) = note {
                let said = edge_note(&next, &model.called(target), note);
                report.edge_notes.push(said);
            }
            return Some((id, Some((target, next, false))));
        }
        let changed = change.is_some();
        let (_, end) = line::reference(&joint.params, &unchanged)?;
        let place = old_line.place(i, end, step, &new_line, changed)?;
        // The station along the new row is the same, not the plane
        // in space. A skew cut must move sideways with its timber.
        let place = match place {
            Place::Station(j) if spaced && matches!(joint.params, JointParams::PlaneCut(_)) => {
                Place::Here(j)
            }
            other => other,
        };
        let target = match place {
            Place::Lost => return Some((id, None)),
            // Its own piece can be the one that is too short now: then another of the row keeps it.
            Place::Wait => *made
                .parts
                .get(key)
                .or_else(|| b.iter().find_map(|p| made.parts.get(&p.key)))?,
            Place::Park(j) | Place::Station(j) | Place::Here(j) | Place::Free(j) => {
                *made.parts.get(&b.get(j)?.key)?
            }
        };
        let new = successor(target)?;
        let waits = matches!(place, Place::Wait);
        let free = waits || matches!(place, Place::Free(_));
        // A ridge, break or eave on the same rafter has its own binding.
        if step.is_none()
            && target == id
            && key.contains("/rafter/")
            && (changed || matches!(place, Place::Station(_)))
        {
            return None;
        }
        if target == id && !free && (old == new || old.frame.x().distance(new.frame.x()) > 1e-8) {
            return None;
        }
        let next = line::placed(joint, old, target, new, end, &place)?;
        if waits {
            let said = edge_note(&next, &model.called(target), line::EdgeNote::Off);
            report.edge_notes.push(said);
        }
        Some((id, Some((target, next, matches!(place, Place::Free(_))))))
    };
    let changes: Vec<_> = unchanged
        .joints()
        .filter(hand)
        .filter_map(|joint| Some((joint.id, changed(joint)?)))
        .collect();
    for (number, (id, result)) in changes {
        handled.insert(number);
        if model.joint(number).is_some() {
            model.remove_joint(number).map_err(model_error)?;
        }
        let Some((target, next, free)) = result else {
            let name = format!("#{} ({})", number.0, unchanged.called(id));
            report.lost_cuts.push((report.lost.len(), number));
            report
                .lost
                .push((format!("Cut {name}"), format!("Schnitt {name}")));
            continue;
        };
        if free {
            grooves.push((next.id, target));
        }
        if next.enabled && !next.tied() {
            if let JointParams::Recess(p) = &next.params
                && let Some(blank) = model.element(target)
                && let Some((from, to)) = p.reach(blank)
                && from < 0.001
                && to > blank.length() - 0.001
            {
                report.short_steps.push((number, model.called(target)));
            }
            carried.push((next.id, target));
        }
        model.put_back_joint(next).map_err(model_error)?;
    }
    for (id, mut gone) in reduced_bores {
        if model.joint(id).is_none() {
            continue; // Already reported as lost with the last timber.
        }
        gone.retain(|e| {
            let Some(key) = old_keys.get(e) else {
                return false;
            };
            key.starts_with(GONE)
                || was
                    .get(key)
                    .and_then(|p| cut_line(p, true))
                    .is_some_and(|row| !rows.1.contains_key(&row))
        });
        if !gone.is_empty() {
            use crate::passed_by::{MORE, listed};
            let (en, de) = listed(&unchanged, &gone, MORE);
            report.edge_notes.push(Message::new(
                format!("Bore {id} remains, but these timbers are gone: {en}."),
                format!("Bohrung {id} bleibt, diese Hölzer entfallen: {de}."),
            ));
        }
    }
    // A missing plane in just one model would count as an old roof plane.
    for id in &handled {
        if model.joint(*id).is_none() {
            unchanged.remove_joint(*id).map_err(model_error)?;
        }
    }
    lost_joints.retain(|(joint, _)| !handled.contains(&joint.id));
    report.cuts = model
        .turn_ends(
            &unchanged,
            |id| !handled.contains(&id) && (!own.contains(&id) || edited.contains(&id)),
            |id| lines.get(&id).copied(),
            |joint, element| {
                resized_plates
                    .get(&element)
                    .copied()
                    .filter(|_| !own.contains(&joint) && !edited.contains(&joint))
            },
        )
        .map_err(model_error)?;
    let transfer = |model: &Model, joint: &Joint, id: ElementId| {
        let key = *old_keys.get(&id)?;
        if reset.contains(key) || by_roof(&joint.id) {
            return None;
        }
        other_piece(joint, (&unchanged, key), (model, &made.parts))
    };
    for (mut joint, name) in lost_joints {
        if let [id] = joint.elements().as_slice()
            && let Some(next) = transfer(model, &joint, *id)
        {
            joint.params = next;
            model.put_back_joint(joint).map_err(model_error)?;
        } else {
            let loss = said_loss(model, &unchanged, &joint);
            report.lost_joints.push((joint.id, name, loss));
        }
    }
    for &(id, element) in &report.cuts.off {
        if resized_plates
            .get(&element)
            .is_none_or(|same| *same == [true, true])
        {
            continue;
        }
        let misses = model.part(element).is_ok_and(|part| {
            part.issues
                .iter()
                .any(|issue| issue.joint == id && !issue.kind.is_advice())
        });
        if !misses {
            // For example a slant across the new joint: do not guess a second owner.
            report.stayed.push((id, model.called(element)));
        } else if let Some(joint) = unchanged.joint(id)
            && let Some(next) = transfer(model, joint, element)
        {
            model.replace_joint(id, next).map_err(model_error)?;
        }
    }
    report.cuts.off.extend(carried);
    report.cuts.grooves.extend(grooves);
    report.cuts.gone.retain(|(id, _)| !by_roof(id));
    for (id, _) in &report.cuts.gone {
        model.remove_joint(*id).map_err(model_error)?;
    }
    for id in edited.difference(&own).copied() {
        let Some(joint) = model.joint(id) else {
            continue;
        };
        let mut parts = joint.params.elements().into_iter();
        let fits = parts.all(|element| {
            let part = model.part(element);
            part.is_ok_and(|part| {
                let mut issues = part.issues.iter();
                !issues.any(|issue| issue.joint == id && !issue.kind.is_advice())
            })
        });
        if fits {
            report.freed_joints.push(id);
            if let Some(key) = left.remove(&id) {
                made.freed_joints.insert(key, id);
            }
        } else {
            model.remove_joint(id).map_err(model_error)?;
            report.unfit_joints.push(id);
        }
    }
    take_pegs(model, made, new, &edited);
    Ok(report)
}

/// Pegs that the construction places itself are meant to lie as they do, however much wood its own rule leaves beside them.
/// One that does not fit since something was changed by hand is so again only if nothing of that is left.
fn take_pegs(model: &mut Model, made: &Made, new: &Built, edited: &BTreeSet<JointId>) {
    let is_as_made = |place: &ElementId| {
        let part = usize::try_from(place.0).ok();
        let Some(part) = part.and_then(|at| new.parts.get(at)) else {
            return false;
        };
        let is = made.parts.get(&part.key).and_then(|id| model.element(*id));
        is.is_some_and(|is| !is_another(is, &part.element))
    };
    let id = |joint: &BuiltJoint| {
        let id = made.joints.get(&joint.key).copied();
        id.filter(|id| !edited.contains(id))
    };
    let timbers = |joint: &BuiltJoint| {
        let timbers = joint.params.elements().into_iter();
        timbers.collect::<BTreeSet<ElementId>>()
    };
    let tenons = new.joints.iter().filter(|joint| {
        matches!(joint.params, JointParams::Tenon(_))
            && id(joint).is_some()
            && joint.params.elements().iter().all(is_as_made)
    });
    let tenons: BTreeSet<BTreeSet<ElementId>> = tenons.map(timbers).collect();
    let pegs = new.joints.iter().filter_map(|joint| {
        let id = id(joint).filter(|_| matches!(joint.params, JointParams::Fastener(_)))?;
        let fits = !model.joint(id)?.strained;
        (fits || tenons.contains(&timbers(joint))).then_some(id)
    });
    let pegs: Vec<JointId> = pegs.collect();
    model.take_pegs_as_drawn(&pegs);
}

/// The joints of the recipe that somebody changed by hand and that are not to be made anew.
fn edited_joints(
    model: &Model,
    made: &Made,
    old: &Built,
    laid: &Laid,
    reset: &BTreeSet<String>,
) -> BTreeSet<JointId> {
    let key_at = |place: ElementId| {
        let part = old.parts.get(usize::try_from(place.0).ok()?);
        part.map(|part| part.key.as_str())
    };
    let by_hand = old.joints.iter().filter_map(|joint| {
        let is = model.joint(*made.joints.get(&joint.key)?)?;
        let keys = joint.params.elements().into_iter().filter_map(key_at);
        let keys: Vec<String> = keys.map(str::to_owned).collect();
        if made.is_reduced(model, is.id, &keys) {
            return None;
        }
        let mut keys = keys.into_iter().chain(made.made_for(&joint.key));
        if keys.any(|key| reset.contains(&key)) {
            return None;
        }
        let id = |place: ElementId| key_at(place).and_then(|key| made.parts.get(key));
        let was = |place| id(place).copied().unwrap_or(ElementId(0));
        let was = joint.params.remapped(&was);
        (!alike(laid.get(&is.id).unwrap_or(&was), &is.params)).then_some(is.id)
    });
    by_hand.collect()
}

/// The timbers moved or deleted by hand in which new ones stand or should stand, with the bay of these.
fn beside(
    model: &Model,
    made: &Made,
    new: &Built,
    before: &BTreeMap<String, ElementId>,
    moved: &BTreeSet<&str>,
) -> BTreeSet<(usize, String, String)> {
    let mut all = BTreeSet::new();
    let Some(bays) = &new.bays else {
        return all;
    };
    let part = |place: &ElementId| new.parts.get(usize::try_from(place.0).ok()?);
    for joint in &new.joints {
        let elements = joint.params.elements();
        let parts: Vec<&BuiltPart> = elements.iter().filter_map(part).collect();
        let is_fresh = |part: &&&BuiltPart| {
            !before.contains_key(&part.key) && made.parts.contains_key(&part.key)
        };
        let Some(bay) = parts
            .iter()
            .find(is_fresh)
            .and_then(|part| bays.get(&part.key))
        else {
            continue;
        };
        for other in parts {
            let name = &other.element.attributes.name;
            if made.deleted.contains(&other.key) {
                all.insert((
                    *bay,
                    format!("{name} (deleted)"),
                    format!("{name} (gelöscht)"),
                ));
            } else if let Some(id) = made.parts.get(&other.key)
                && moved.contains(other.key.as_str())
            {
                all.insert((*bay, model.called(*id), model.called(*id)));
            }
        }
    }
    all
}

/// Where the fasteners of a recipe are that do not lie as it says, and nobody changed.
type Laid = BTreeMap<JointId, JointParams>;

/// The fasteners of a recipe at timbers that were changed by hand. Whoever moves such a timber or gives it another section
/// takes its fasteners along, see `settle.rs`. So they lie elsewhere than the recipe says and were not changed themselves.
fn laid(model: &Model, made: &Made, built: &Built) -> Result<Laid, CommandError> {
    let parts = built.parts.iter().map(|part| {
        let id = made.parts.get(&part.key).copied();
        (id.unwrap_or(ElementId(0)), &part.element)
    });
    let parts: Vec<(ElementId, &Element)> = parts.collect();
    let id = |place: ElementId| {
        let part = usize::try_from(place.0).ok().and_then(|at| parts.get(at));
        part.map_or(ElementId(0), |(id, _)| *id)
    };
    let mut others: BTreeMap<ElementId, [&Element; 2]> = BTreeMap::new();
    for (id, own) in &parts {
        if let Some(is) = model.element(*id).filter(|is| is_another(is, own)) {
            others.insert(*id, [*own, is]);
        }
    }
    let mut own: Vec<(JointId, JointParams)> = Vec::new();
    for joint in &built.joints {
        let there = made.joints.get(&joint.key).copied();
        let Some(there) = there.filter(|id| model.joint(*id).is_some()) else {
            continue;
        };
        let params = joint.params.remapped(&id);
        let elements = params.elements();
        if elements.iter().any(|id| others.contains_key(id))
            && elements.iter().all(|id| model.element(*id).is_some())
        {
            own.push((there, params));
        }
    }
    let fasteners = own.iter();
    let fasteners = fasteners.filter(|(_, params)| matches!(params, JointParams::Fastener(_)));
    let fasteners: BTreeSet<JointId> = fasteners.map(|(id, _)| *id).collect();
    if fasteners.is_empty() {
        return Ok(Laid::new());
    }
    let mut before = model.clone();
    for (id, [own, _]) in &others {
        let own = Element::clone(own);
        before.replace_element(*id, own).map_err(model_error)?;
    }
    for (id, params) in own {
        before.replace_joint(id, params).map_err(model_error)?;
    }
    let mut after = before.clone();
    for (id, [_, is]) in &others {
        let is = Element::clone(is);
        after.replace_element(*id, is).map_err(model_error)?;
    }
    let settled = after.settle_fasteners(&before, |id| fasteners.contains(&id));
    settled.map_err(model_error)?;
    let laid = fasteners.into_iter().filter_map(|id| {
        let joint = after.joint(id)?;
        Some((id, joint.params.clone()))
    });
    Ok(laid.collect())
}

/// A joint of the recipe that somebody changed: as the recipe made it, and as it wants it now.
struct Changed {
    id: JointId,
    was: JointParams,
    wanted: JointParams,
}

/// Lets the fasteners at timbers that were changed by hand lie as these do, and the joints that were changed by hand follow.
fn follow_joints(
    model: &mut Model,
    made: &Made,
    new: &Built,
    unchanged: &Model,
    changed: Vec<Changed>,
) -> Result<(), CommandError> {
    let mut laid = laid(model, made, new)?;
    let mut moved: BTreeMap<JointId, JointParams> = BTreeMap::new();
    for Changed { id, was, wanted } in changed {
        let wanted = laid.remove(&id).unwrap_or(wanted);
        let Some(is) = model.joint(id).map(|joint| &joint.params) else {
            continue;
        };
        let (next, has_own_place) = merged_joint(&was, is, &wanted);
        if has_own_place {
            moved.insert(id, next);
        } else if !alike(&next, is) {
            // Values that do not go together any more leave the joint as it was.
            let _ = model.replace_joint(id, next);
        }
    }
    for (id, params) in laid {
        if model
            .joint(id)
            .is_some_and(|is| !alike(&is.params, &params))
        {
            model.replace_joint(id, params).map_err(model_error)?;
        }
    }
    // One that was put somewhere by hand goes along like any other.
    let settled = model.settle_fasteners(unchanged, |id| moved.contains_key(&id));
    settled.map_err(model_error)?;
    for (id, next) in moved {
        let is = model.joint(id).map(|joint| &joint.params);
        if let (JointParams::Fastener(mut next), Some(JointParams::Fastener(is))) = (next, is) {
            next.axes = is.axes;
            // The plate went along with its timbers.
            let at = is.parts.plate.and_then(|plate| plate.at);
            if let Some(plate) = &mut next.parts.plate {
                plate.at = at;
            }
            if next != *is {
                let _ = model.replace_joint(id, JointParams::Fastener(next));
            }
        }
    }
    Ok(())
}

/// Whether the recipe wants this joint as it did, between timbers that it draws where they were.
fn is_drawn_as_before(joint: &BuiltJoint, old: &Built, new: &Built) -> bool {
    fn part(built: &Built, place: ElementId) -> Option<&BuiltPart> {
        built.parts.get(usize::try_from(place.0).ok()?)
    }
    let Some(was) = old.joints.iter().find(|was| was.key == joint.key) else {
        return false;
    };
    let (before, now) = (was.params.elements(), joint.params.elements());
    let places: HashMap<_, _> = before.iter().copied().zip(now.iter().copied()).collect();
    let was = was
        .params
        .remapped(&|place| places.get(&place).copied().unwrap_or(place));
    before.len() == now.len()
        && places.iter().all(|(was, is)| {
            let both = part(old, *was).zip(part(new, *is));
            both.is_some_and(|(was, is)| {
                was.key == is.key && !is_another(&was.element, &is.element)
            })
        })
        && alike(&was, &joint.params)
}

/// The same for the joints. The parts are in place. Gives back those that somebody changed; they are as they were.
fn apply_joints(
    model: &mut Model,
    made: &mut Made,
    (before, laid): (&BTreeMap<String, ElementId>, &Laid),
    old: &Built,
    new: &Built,
    reset: &BTreeSet<String>,
    unheld: &mut BTreeSet<String>,
) -> Result<Vec<Changed>, CommandError> {
    let mut changed = Vec::new();
    // A joint names its parts by their place in the list.
    fn key_at(built: &Built, place: ElementId) -> Option<&String> {
        let part = built.parts.get(usize::try_from(place.0).ok()?);
        part.map(|part| &part.key)
    }
    let old_id = |place: ElementId| {
        let id = key_at(old, place).and_then(|key| before.get(key));
        id.copied().unwrap_or(ElementId(0))
    };
    let was: HashMap<&str, &JointParams> = old
        .joints
        .iter()
        .map(|joint| (joint.key.as_str(), &joint.params))
        .collect();
    let mut all_keys = Vec::with_capacity(new.joints.len());
    for joint in &new.joints {
        let places = joint.params.elements().into_iter();
        let keys = places.filter_map(|at| key_at(new, at)).cloned();
        let keys: Vec<String> = keys.chain(made.made_for(&joint.key)).collect();
        let is_reset = keys.iter().any(|key| reset.contains(key));
        if is_reset {
            made.deleted_joints.remove(&joint.key);
        }
        all_keys.push((keys, is_reset));
    }
    for (joint, (keys, is_reset)) in new.joints.iter().zip(all_keys) {
        let id = made.joints.get(&joint.key).copied();
        let id = id.filter(|id| model.joint(*id).is_some());
        // One that lost a timber by hand goes on in the others.
        if let Some(id) = id
            && made.is_reduced(model, id, &keys)
            && !(joint.key.contains("/tie/") && joint.key.contains("/bolt/"))
            && !made.lacks_reason(&joint.key, None)
        {
            continue;
        }
        // It may sit in another piece of a sawn timber whose first piece was deleted. The recipe does
        // not know that piece: the joint stays only where nothing changes at all.
        let mut missing = keys.iter().filter(|key| !made.parts.contains_key(*key));
        let is_sawn = missing.next().is_some_and(|key| made.deleted.contains(key))
            && missing.all(|key| made.deleted.contains(key));
        let sits = id
            .and_then(|id| model.joint(id))
            .filter(|is| is_sawn && is.params.elements().len() == joint.params.elements().len());
        if let Some(is) = sits
            && !made.lacks_reason(&joint.key, None)
        {
            if !is_reset && is_drawn_as_before(joint, old, new) {
                continue;
            }
            let elements = is.params.elements().into_iter();
            let rest = elements.filter(|id| !made.parts.values().any(|own| own == id));
            unheld.extend(rest.map(|id| model.called(id)));
        }
        // A joint needs all its parts, and what it is made for.
        if keys.len() < joint.params.elements().len()
            || keys.iter().any(|key| !made.parts.contains_key(key))
            || made.lacks_reason(&joint.key, None)
        {
            made.joints.remove(&joint.key);
            if let Some(id) = id {
                model.remove_joint(id).map_err(model_error)?;
            }
            continue;
        }
        let parts = &made.parts;
        let new_id = |place: ElementId| {
            let id = key_at(new, place).and_then(|key| parts.get(key));
            id.copied().unwrap_or(ElementId(0))
        };
        let wanted = joint.params.remapped(&new_id);
        match id.and_then(|id| model.joint(id)) {
            Some(is) => {
                let id = is.id;
                let was = was.get(joint.key.as_str()).map(|was| was.remapped(&old_id));
                let was = was.map(|was| laid.get(&id).cloned().unwrap_or(was));
                let was = was.filter(|was| !is_reset && !alike(was, &is.params));
                if let Some(was) = was {
                    changed.push(Changed { id, was, wanted });
                } else if !alike(&is.params, &wanted) {
                    model.replace_joint(id, wanted).map_err(model_error)?;
                }
            }
            None if made.deleted_joints.contains(&joint.key) => {}
            None => {
                // One that stayed there when the recipe had none belongs to it again, as it is.
                let there = made.freed_joints.remove(&joint.key);
                let there = there.filter(|id| {
                    let own = model.joint(*id).map(|own| own.params.elements());
                    own.is_some_and(|own| own == wanted.elements())
                });
                let id = match there {
                    Some(id) => id,
                    None => model.add_joint(wanted).map_err(model_error)?,
                };
                made.joints.insert(joint.key.clone(), id);
            }
        }
    }
    Ok(changed)
}

/// Joints that a recipe makes. Walls make none, so there is no command yet that shows this.
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use frato_geom::{DVec2, DVec3, Frame};
    use frato_timber::{Notch, PlaneCut, Section};

    use super::*;
    use crate::recipe::BuiltJoint;

    /// Three beams `w1/a`, `w1/b` and `w1/c`; `b` and `c` are let into `a` with this clearance, by the
    /// joints of the same names.
    fn built(clearance: f64, joints: &[&str]) -> Built {
        let names = ["w1/a", "w1/b", "w1/c"];
        let section = Section::Rect {
            width: 60.0,
            height: 60.0,
        };
        let frame = |n: usize| Frame::new(DVec3::Y * (100.0 * n as f64), DVec3::X, DVec3::Y);
        let parts = names.iter().enumerate().map(|(n, key)| BuiltPart {
            key: (*key).to_owned(),
            element: Element::beam(frame(n).unwrap(), section, 1000.0).unwrap(),
            anchor: frame(0).unwrap(),
            hold: DVec2::ZERO,
            run: None,
        });
        let joints = joints.iter().map(|key| {
            let guest = names.iter().position(|name| name == key).unwrap();
            BuiltJoint {
                key: (*key).to_owned(),
                params: notch(0, guest as u64, clearance),
            }
        });
        Built {
            parts: parts.collect(),
            joints: joints.collect(),
            ..Built::default()
        }
    }

    fn notch(host: u64, guest: u64, clearance: f64) -> JointParams {
        JointParams::Notch(Notch {
            hosts: vec![ElementId(host)],
            guests: vec![ElementId(guest)],
            clearance,
        })
    }

    #[test]
    fn joints_of_a_recipe_follow_it_but_for_what_was_done_by_hand() {
        const BOTH: [&str; 2] = ["w1/b", "w1/c"];
        let mut model = Model::new();
        let mut made = Made::default();
        let mut step = |old: &Built, new: &Built, reset: &[&str], hand: &dyn Fn(&mut Model)| {
            hand(&mut model);
            made.prune(&mut model);
            let by_hand = ByHand {
                changed_lines: Default::default(),
                counted: Default::default(),
                stops: Default::default(),
                numbers: BTreeMap::new(),
                names: &Names::default(),
                reset: &reset.iter().map(|key| (*key).to_owned()).collect(),
                by_rule: BTreeSet::new(),
            };
            apply(&mut model, &mut made, old, new, &by_hand).unwrap();
            let joints = model
                .joints()
                .map(|joint| (joint.id.0, joint.params.clone()));
            joints.collect::<Vec<_>>()
        };
        let nothing = |_: &mut Model| {};
        // Elements and joints are counted from 1.
        let first = step(&Built::default(), &built(1.0, &BOTH), &[], &nothing);
        assert_eq!(first, [(1, notch(1, 2, 1.0)), (2, notch(1, 3, 1.0))]);
        // The first gets another clearance by hand and keeps it; the second follows.
        let hand = |model: &mut Model| {
            model.replace_joint(JointId(1), notch(1, 2, 9.0)).unwrap();
        };
        let next = step(&built(1.0, &BOTH), &built(2.0, &BOTH), &[], &hand);
        assert_eq!(next, [(1, notch(1, 2, 9.0)), (2, notch(1, 3, 2.0))]);
        // Deleted, the second stays away until its part is reset; so does the change of the first.
        let hand = |model: &mut Model| {
            model.remove_joint(JointId(2)).unwrap();
        };
        let next = step(&built(2.0, &BOTH), &built(3.0, &BOTH), &[], &hand);
        assert_eq!(next, [(1, notch(1, 2, 9.0))]);
        let next = step(&built(3.0, &BOTH), &built(3.0, &BOTH), &["w1/c"], &nothing);
        assert_eq!(next, [(1, notch(1, 2, 9.0)), (3, notch(1, 3, 3.0))]);
        // Without its part there is no joint. Reset, both are made anew.
        let hand = |model: &mut Model| {
            model.remove_element(ElementId(2)).unwrap();
        };
        let next = step(&built(3.0, &BOTH), &built(4.0, &BOTH), &[], &hand);
        assert_eq!(next, [(3, notch(1, 3, 4.0))]);
        let next = step(&built(4.0, &BOTH), &built(4.0, &BOTH), &["w1/b"], &nothing);
        assert_eq!(next, [(3, notch(1, 3, 4.0)), (4, notch(1, 4, 4.0))]);
        // A joint that the recipe has no more goes; one that a person made stays.
        let hand = |model: &mut Model| {
            model.add_joint(notch(1, 3, 7.0)).unwrap();
        };
        let next = step(&built(4.0, &BOTH), &built(4.0, &["w1/b"]), &[], &hand);
        assert_eq!(next, [(4, notch(1, 4, 4.0)), (5, notch(1, 3, 7.0))]);
        // A cut that was changed by hand stays when the recipe has none there, and is the same one when it has one
        // again. Afterwards the recipe leaves it as it is.
        let cut = |id: u64, x: f64| {
            JointParams::PlaneCut(PlaneCut {
                element: ElementId(id),
                point: DVec3::X * x,
                normal: DVec3::X,
                keep: DVec3::ZERO,
            })
        };
        let with_cut = |x: f64| {
            let mut built = built(4.0, &[]);
            let (key, params) = ("w1/a/bevel".to_owned(), cut(0, x));
            built.joints.push(BuiltJoint { key, params });
            built
        };
        let hand = |model: &mut Model| {
            model.remove_joint(JointId(5)).unwrap();
        };
        let next = step(&built(4.0, &["w1/b"]), &with_cut(900.0), &[], &hand);
        assert_eq!(next, [(6, cut(1, 900.0))]);
        let hand = |model: &mut Model| {
            model.replace_joint(JointId(6), cut(1, 950.0)).unwrap();
        };
        let next = step(&with_cut(900.0), &built(4.0, &[]), &[], &hand);
        assert_eq!(next, [(6, cut(1, 950.0))]);
        for x in [800.0, 700.0] {
            let old = if x > 750.0 {
                built(4.0, &[])
            } else {
                with_cut(800.0)
            };
            let next = step(&old, &with_cut(x), &[], &nothing);
            assert_eq!(next, [(6, cut(1, 950.0))]);
        }
    }
}
