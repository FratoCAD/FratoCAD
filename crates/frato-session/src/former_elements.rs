//! The elements of walls, floors and roofs across a file and across versions of the program.
//!
//! An element is what its timbers were cut for: what is in it, what it weighs and where it hangs belong to the parts in
//! the drawing, and not to what a later version would make of the same values. So a file keeps the elements as they were
//! worked out last ([`noted`]), and they stay until their wall, floor or roof is worked out anew.
//!
//! Files of versions that did not keep them ([`as_they_were`]): what has the parts of today has the elements of today. A
//! wall or a floor in one piece is found again as long as everything is certain that its weight and its points come from.
//! Of anything else the assemblies say at most what is in an element. It is [`BuiltElement::is_unsure`] then: no weight and
//! no lifting points, but a note. Specification: `docs/specs/elements.md`, section 5.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::Message;
use frato_geom::{DVec3, OutlineWork};
use frato_timber::{ElementId, MAX_COORDINATE, Model};
use frato_wall::{LayerRole, Wall};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::assemblies::Assemblies;
use crate::constructions::{Constructions, Made, named};
use crate::element_numbers::ElementNumbers;
use crate::elements::{BuiltElement, PieceOf};
use crate::floor_rules::too_much_between;
use crate::former::beginning;
use crate::handwork::near;
use crate::hang::{HandLift, Tape, Unmade};
use crate::insulation::Filled;
use crate::recipe::Recipe;
use crate::wall_plan::direction;

/// In the entry of a construction for a file.
const ELEMENTS: &str = "elements";
/// The same for the parts that are in none of them, such as a ridge purlin.
const IN_NONE: &str = "in_no_element";
/// Most elements of one construction in a file, and most rooms with insulation or layers without parts in one of them.
const MOST_ELEMENTS: usize = 10_000;
const MOST_FILLED: usize = 10_000;
/// Most corners of such a room, with those of its holes and with its ends. What the program makes has less than half.
const MOST_CORNERS: usize = 2_000;
/// Longest word or key in them, in characters.
const LONGEST_WORD: usize = 1000;
/// So far from 1 a direction may be long, and so far from a right angle.
const SQUARE: f64 = 1e-6;
/// Insulation whose thickness differs by no more is that of the same layer, in millimetres.
const SAME_LAYER: f64 = 0.1;

/// The elements by the number of their wall, floor or roof.
pub(crate) type ByUnit = BTreeMap<u32, Vec<BuiltElement>>;

pub(crate) fn by_unit(elements: Vec<BuiltElement>) -> ByUnit {
    let mut all = ByUnit::new();
    for element in elements {
        all.entry(element.of.number()).or_default().push(element);
    }
    all
}

/// Whether constructions of this kind can have elements.
fn has_elements(recipe: &Recipe) -> bool {
    matches!(
        recipe,
        Recipe::Walls(_) | Recipe::Floor(_) | Recipe::Roof(_)
    )
}

/// Adds the elements of a construction to its entry for a file, and which of its parts are in none.
pub(crate) fn note(entry: &mut Value, recipe: &Recipe, elements: &[BuiltElement], made: &Made) {
    let held: BTreeSet<&String> = elements.iter().flat_map(|own| &own.parts).collect();
    let others = made.parts.keys().filter(|key| !held.contains(key));
    let others: Vec<&String> = others.collect();
    // A roof that is not taken apart has none, and that needs no list of all its parts.
    let is_needed = !elements.is_empty() && !others.is_empty();
    if let Some(entry) = entry.as_object_mut()
        && has_elements(recipe)
        && let Ok(elements) = serde_json::to_value(elements)
    {
        entry.insert(ELEMENTS.to_owned(), elements);
        if is_needed {
            entry.insert(IN_NONE.to_owned(), json!(others));
        }
    }
}

/// Without what the recipe says of it in any case.
fn bare(elements: &[BuiltElement]) -> Vec<BuiltElement> {
    let mut all = elements.to_vec();
    for element in &mut all {
        element.name.clear();
        element.weight = 0.0;
        element.is_carried = false;
        element.hang.by_hand.clear();
    }
    all
}

fn alike(one: &[BuiltElement], other: &[BuiltElement]) -> bool {
    one.len() == other.len()
        && match (serde_json::to_value(one), serde_json::to_value(other)) {
            (Ok(one), Ok(other)) => near(&one, &other),
            _ => false,
        }
}

/// Whether the elements of a unit are the same but for words such as names and materials.
pub(crate) fn say_the_same(one: &[BuiltElement], other: &[BuiltElement]) -> bool {
    let wordless = |elements: &[BuiltElement]| {
        let mut all = bare(elements);
        for element in &mut all {
            for word in words(element) {
                word.clear();
            }
        }
        all
    };
    alike(&wordless(one), &wordless(other))
}

/// What layers without parts are called, and of what they and the insulation are.
fn words(element: &mut BuiltElement) -> impl Iterator<Item = &mut String> {
    let hang = &mut element.hang;
    let unmade = hang.unmade.iter_mut();
    let unmade = unmade.flat_map(|own| [&mut own.name, &mut own.material]);
    unmade.chain(hang.filled.iter_mut().map(|own| &mut own.material))
}

/// The elements of a construction in a file, as far as they are not those of today; none if the file does not keep them, or
/// not in a way that can be used. Every part that is there has to be in an element, or be named as one that is in none.
pub(crate) fn noted(
    entry: &Map<String, Value>,
    recipe: &Recipe,
    today: &[BuiltElement],
    made: &Made,
) -> Option<ByUnit> {
    let list = entry.get(ELEMENTS)?.as_array()?;
    if list.len() > MOST_ELEMENTS {
        return None;
    }
    let mut elements: Vec<BuiltElement> = Vec::with_capacity(list.len());
    let mut keys = BTreeSet::new();
    let mut parts = BTreeSet::new();
    let mut work = OutlineWork::default();
    for own in list {
        let mut own = BuiltElement::deserialize(own).ok()?;
        let mut held = own.parts.iter();
        let is_own = is_of(recipe, &own)
            && keys.insert(own.key.clone())
            && held.all(|key| {
                recipe.unit_of(key) == Some(own.of.number()) && parts.insert(key.clone())
            });
        if !is_own || !is_sound(&mut own, &mut work) {
            return None;
        }
        elements.push(own);
    }
    let others = entry.get(IN_NONE).and_then(Value::as_array);
    let others = others.into_iter().flatten().filter_map(Value::as_str);
    let others: BTreeSet<&str> = others.collect();
    let is_known = |key: &String| parts.contains(key) || others.contains(key.as_str());
    if !made.parts.keys().all(is_known) {
        return None;
    }
    let (mut noted, mut today) = (by_unit(elements), by_unit(today.to_vec()));
    let mut all = ByUnit::new();
    for unit in recipe.units() {
        let own = noted.remove(&unit).unwrap_or_default();
        let now = today.remove(&unit).unwrap_or_default();
        if !alike(&bare(&own), &bare(&now)) {
            if !are_as_full(&own, &now) {
                return None;
            }
            all.insert(unit, own);
        }
    }
    Some(all)
}

/// Whether each element of a unit has the insulation and the layers without parts that all of those of today have. They
/// come from the layers of the unit, and with other layers it would have been worked out anew.
fn are_as_full(own: &[BuiltElement], today: &[BuiltElement]) -> bool {
    let is_filled = |element: &BuiltElement, room: &Filled| {
        element.hang.filled.iter().any(|own| {
            own.material == room.material && (own.thickness - room.thickness).abs() <= SAME_LAYER
        })
    };
    let has_layer = |element: &BuiltElement, layer: &Unmade| {
        let mut unmade = element.hang.unmade.iter();
        unmade.any(|own| own.material == layer.material)
    };
    let Some(first) = today.first() else {
        return true;
    };
    let mut sure = own.iter().filter(|element| !element.is_unsure);
    sure.all(|element| {
        // Not all of today may have a room, such as one between battens: then one with the same parts has to have it.
        let same = today.iter().find(|now| now.parts == element.parts);
        let mut of_same = same.into_iter().flat_map(|now| &now.hang.filled);
        if !of_same.all(|room| is_filled(element, room)) {
            return false;
        }
        let mut rooms = first.hang.filled.iter();
        let mut layers = first.hang.unmade.iter();
        rooms.all(|room| is_filled(element, room) || !today.iter().all(|now| is_filled(now, room)))
            && layers.all(|layer| {
                has_layer(element, layer) || !today.iter().all(|now| has_layer(now, layer))
            })
    })
}

/// Whether no room is in the list twice.
fn are_once(rooms: &[Filled]) -> bool {
    let mut known = BTreeSet::new();
    let mut rooms = rooms.iter().map(serde_json::to_string);
    rooms.all(|room| room.is_ok_and(|room| known.insert(room)))
}

fn is_of(recipe: &Recipe, element: &BuiltElement) -> bool {
    let is_kind = matches!(
        (recipe, element.of),
        (Recipe::Walls(_), PieceOf::Wall(_))
            | (Recipe::Floor(_), PieceOf::Floor(_))
            | (Recipe::Roof(_), PieceOf::Roof(_))
    );
    is_kind && recipe.unit_of(&element.key) == Some(element.of.number())
}

/// A file may hold anything. What is worked out from these numbers has to stay a number.
fn is_sound(own: &mut BuiltElement, work: &mut OutlineWork) -> bool {
    let is_near = |place: DVec3| place.is_finite() && place.abs().max_element() <= MAX_COORDINATE;
    let is_unit = |way: DVec3| (way.length() - 1.0).abs() <= SQUARE;
    let is_word = |word: &String| word.chars().count() <= LONGEST_WORD;
    let is_roof = matches!(own.of, PieceOf::Roof(_));
    let hang = &mut own.hang;
    let numbers = [
        own.from,
        own.to,
        own.weight,
        hang.tape_at,
        hang.heaviest,
        own.number as f64,
        hang.roof_windows as f64,
    ];
    let mut numbers = numbers.into_iter().chain(own.along.into_iter().flatten());
    let lists = [&own.parts, &hang.tape_on, &hang.timbers, &hang.plates];
    let mut said = lists.into_iter().flatten().chain([&own.key, &own.name]);
    let is_placed = is_unit(hang.across)
        && hang.across.z.abs() <= SQUARE
        && hang
            .slope
            .is_none_or(|slope| is_unit(slope) && slope.dot(hang.across).abs() <= SQUARE)
        && is_near(hang.origin)
        && own.slope.is_none_or(|slope| is_near(slope.frame.origin()));
    is_placed
        && (own.slope.is_some(), hang.slope.is_some()) == (is_roof, is_roof)
        && numbers.all(|number| number.is_finite() && number.abs() <= MAX_COORDINATE)
        && own.from <= own.to
        && own.weight >= 0.0
        && said.all(is_word)
        && hang.unmade.len().max(hang.filled.len()) <= MOST_FILLED
        && hang.unmade.iter().all(|layer| {
            let mut words = [&layer.name, &layer.material].into_iter();
            words.all(is_word)
                && layer.beside.iter().all(is_word)
                && (0.0..=1e6).contains(&layer.share)
                && is_near(layer.shift)
        })
        && hang.filled.iter_mut().all(|room| {
            let mut corners = room.outline.outer().iter();
            let holes = room.outline.holes().iter().map(Vec::len);
            let count = corners.len() + holes.sum::<usize>() + room.ends.len();
            count <= MOST_CORNERS
                && is_word(&room.material)
                && room.thickness > 0.0
                && room.thickness <= MAX_COORDINATE
                && is_near(room.frame.origin())
                && corners.all(|corner| is_near(corner.extend(0.0)))
                && room.ends.iter().all(|end| is_near(end.origin()))
                && room.outline.check(work).is_ok()
        })
        && are_once(&hang.filled)
}

/// Parts that this version makes in another way than they are in the drawing, not at all, or that are missing there; and
/// whether each is a sheet.
pub(crate) type Others = BTreeMap<String, bool>;

/// What a file says of its elements in other places.
#[derive(Clone, Copy)]
pub(crate) struct KnownElements<'a> {
    pub assemblies: &'a Assemblies,
    pub numbers: &'a ElementNumbers,
}

/// The elements of a file that does not keep them, as far as they are not those of today.
pub(crate) fn as_they_were(
    recipe: &Recipe,
    today: &[BuiltElement],
    others: &Others,
    made: &Made,
    (model, file): (&Model, KnownElements<'_>),
) -> ByUnit {
    // The parts of a roof are held against what the version made that divided it.
    if !matches!(recipe, Recipe::Walls(_) | Recipe::Floor(_)) {
        return ByUnit::new();
    }
    let mut apart: BTreeMap<u32, Others> = BTreeMap::new();
    for (key, is_sheet) in others {
        if let Some(unit) = recipe.unit_of(key) {
            let own = apart.entry(unit).or_default();
            own.insert(key.clone(), *is_sheet);
        }
    }
    // Its parts may be where they were, and yet be divided in another way: then an element is in several assemblies.
    let (owner, _) = file.assemblies.owners();
    for own in today.iter().filter(|own| !own.is_whole) {
        let ids = own.parts.iter().filter_map(|key| made.parts.get(key));
        let homes: BTreeSet<&u64> = ids.filter_map(|id| owner.get(id)).collect();
        if homes.len() > 1 {
            apart.entry(own.of.number()).or_default();
        }
    }
    let mut today = by_unit(today.to_vec());
    let mut all = ByUnit::new();
    for (unit, others) in apart {
        let now = today.remove(&unit).unwrap_or_default();
        let Some(first) = now.first() else { continue };
        let own = in_one_piece(recipe, &now, &others, made, model).map(|own| vec![own]);
        let own = own.unwrap_or_else(|| {
            let parts = made.parts.iter();
            let parts = parts.filter(|(key, _)| recipe.unit_of(key) == Some(unit));
            let mut own = by_assemblies(first, &now, &parts.collect::<Vec<_>>(), file);
            if let Recipe::Walls(plan) = recipe
                && let Some(wall) = plan.wall(unit)
            {
                for element in &mut own {
                    put_along(element, wall, made, model);
                }
            }
            own
        });
        all.insert(unit, own);
    }
    all
}

/// A wall or a floor in one piece with parts of another version: all of them are in it. None if something is another from
/// which its weight or its points come otherwise.
///
/// The room for insulation is that of the layer, and the timbers in the drawing are taken out of it. Studs may stand
/// anywhere then, but plates that end elsewhere, or battens in a layer with insulation, may mean another room. The
/// tape is put on the plates too, or on what comes first if there are none.
fn in_one_piece(
    recipe: &Recipe,
    today: &[BuiltElement],
    others: &Others,
    made: &Made,
    model: &Model,
) -> Option<BuiltElement> {
    let [own] = today else { return None };
    let hang = &own.hang;
    let is_fine = |(key, is_sheet): (&String, &bool)| {
        *is_sheet
            || match recipe {
                // A joist that only this version makes is just not there.
                Recipe::Floor(plan) => {
                    let is_missing = !made.has_part(key) && hang.filled.is_empty();
                    is_missing || plan.layer_side(key).is_some()
                }
                Recipe::Walls(plan) => {
                    // A gable of its own has the layers of its wall.
                    let room = plan
                        .layer_of(&key.replacen("/g", "/l", 1))
                        .and_then(|(wall, at)| wall.layers.get(at));
                    let is_apart = room.is_some_and(|layer| {
                        layer.role == LayerRole::Framing || layer.fill.trim().is_empty()
                    });
                    is_apart && hang.tape != Tape::Timbers && !key.contains("plate")
                }
                _ => false,
            }
    };
    if !own.is_whole || !others.iter().all(is_fine) {
        return None;
    }
    // Only this version makes some of them, and only the other one made some.
    let known: BTreeSet<&String> = own.parts.iter().collect();
    let more = others.keys().filter(|key| {
        let id = made.parts.get(*key);
        !known.contains(key) && id.is_some_and(|id| model.element(*id).is_some())
    });
    let more: Vec<&String> = more.collect();
    // A gable that is a piece of its own is no part of the wall under it.
    let half = |key: &String| {
        let step = key.split('/').nth(1);
        step.and_then(|step| step.chars().next())
    };
    let halves: BTreeSet<Option<char>> = own.parts.iter().map(half).collect();
    let is_wall = matches!(recipe, Recipe::Walls(_));
    if is_wall && more.iter().any(|key| !halves.contains(&half(key))) {
        return None;
    }
    let mut own = own.clone();
    own.parts.retain(|key| made.has_part(key));
    own.parts.extend(more.iter().map(|key| (*key).clone()));
    // One that another version put there is not known as a stud that carries.
    own.hang.timbers.retain(|key| !others.contains_key(key));
    own.hang.tape_on.retain(|key| made.has_part(key));
    for layer in &mut own.hang.unmade {
        let Some(first) = layer.beside.first() else {
            continue;
        };
        let place = beginning(first, 2).to_owned();
        let sheets = more
            .iter()
            .filter(|key| others.get(**key) == Some(&true) && beginning(key, 2) == place);
        layer.beside.extend(sheets.map(|key| (*key).clone()));
        layer.beside.retain(|key| made.has_part(key));
    }
    Some(own)
}

/// Where the parts of an element begin and end along its wall: its number stands there on plans.
fn put_along(element: &mut BuiltElement, wall: &Wall, made: &Made, model: &Model) {
    let way = direction(wall);
    let own = element.parts.iter().filter_map(|key| made.parts.get(key));
    let own = own.filter_map(|id| model.element(*id));
    let places = own.filter_map(|own| {
        let (own, frame) = (own.own_bounds()?, &own.frame);
        let begins = (frame.origin().truncate() - wall.start).dot(way);
        let axes = [frame.x(), frame.y(), frame.z()].map(|axis| axis.truncate().dot(way));
        let sides = own.min.to_array().into_iter().zip(own.max.to_array());
        let sides = sides
            .zip(axes)
            .map(|((min, max), axis)| [min * axis, max * axis]);
        let ends = sides.fold([begins; 2], |[from, to], [a, b]| {
            [from + a.min(b), to + a.max(b)]
        });
        Some(ends)
    });
    let ends = places.reduce(|[from, to], [a, b]| [from.min(a), to.max(b)]);
    if let Some([from, to]) = ends {
        (element.from, element.to) = (from, to);
    }
}

/// `Wall 1` and 2 of `Wall 1 / 2`.
fn numbered(name: &str) -> Option<(&str, usize)> {
    let (title, number) = name.trim().rsplit_once(" / ")?;
    Some((title, number.parse().ok()?))
}

fn title(name: &str) -> &str {
    numbered(name).map_or(name, |(title, _)| title)
}

/// What is in each element by the assemblies that the other version made of them, which are called like an element of today
/// or hold most of one. Nothing else is known of them.
fn by_assemblies(
    first: &BuiltElement,
    today: &[BuiltElement],
    parts: &[(&String, &ElementId)],
    file: KnownElements<'_>,
) -> Vec<BuiltElement> {
    let assemblies = file.assemblies;
    let unsure = |own: &BuiltElement| {
        let mut own = own.clone();
        own.is_unsure = true;
        own.weight = 0.0;
        own
    };
    let (owner, _) = assemblies.owners();
    let mut held: BTreeMap<u64, Vec<&String>> = BTreeMap::new();
    for (key, id) in parts {
        if let Some(assembly) = owner.get(id) {
            held.entry(*assembly).or_default().push(key);
        }
    }
    let mut left: Vec<&BuiltElement> = today.iter().filter(|own| !own.is_whole).collect();
    let mut found = Vec::new();
    for (id, keys) in held {
        let Some(name) = assemblies.get(id).map(|own| own.name.as_str()) else {
            continue;
        };
        let keys: BTreeSet<&String> = keys.into_iter().collect();
        let shared = |own: &BuiltElement| own.parts.iter().filter(|key| keys.contains(key)).count();
        let of_unit = numbered(name).filter(|(of, _)| {
            let mut titles = today.iter().map(|own| title(&own.name));
            titles.any(|title| title == *of)
        });
        let most = left.iter().enumerate();
        let most = most.max_by_key(|(_, own)| shared(own));
        let most = most.filter(|(_, own)| 2 * shared(own) > own.parts.len());
        let most = most.map(|(place, _)| place);
        if of_unit.is_none() && most.is_none() {
            continue;
        }
        let mut own = unsure(most.map_or(first, |place| left.remove(place)));
        // The one of today may stand elsewhere, so it is another one. The number is that of the older one.
        let unit = beginning(&own.key, 1).to_owned();
        let number = assemblies.get(id).and_then(|own| own.number);
        let key = number.and_then(|number| file.numbers.key_of(number, &unit));
        let key = key.filter(|key| found.iter().all(|own: &BuiltElement| own.key != *key));
        own.key = key.map_or_else(|| format!("{unit}/x{id}"), str::to_owned);
        own.joint = None;
        own.is_whole = false;
        if let Some((_, number)) = of_unit {
            own.name = name.trim().to_owned();
            own.number = number;
        }
        own.parts = keys.into_iter().cloned().collect();
        found.push(own);
    }
    if found.is_empty() {
        // Every element is an assembly, so this was in one piece. A gable may have been one of its own.
        if today.iter().any(|own| own.key.contains("/g")) {
            return today.iter().map(unsure).collect();
        }
        let mut own = unsure(first);
        own.key = format!("{}/", beginning(&own.key, 1));
        own.name = title(&own.name).to_owned();
        own.joint = None;
        own.is_whole = true;
        own.parts = parts.iter().map(|(key, _)| (*key).clone()).collect();
        return vec![own];
    }
    found.sort_by(|a, b| (a.number, &a.key).cmp(&(b.number, &b.key)));
    found
}

/// The elements that the drawing has: those that are remembered, and those of `today` of all other units.
pub(crate) fn shown(
    former: &ByUnit,
    today: Vec<BuiltElement>,
    lifts: &[HandLift],
) -> Vec<BuiltElement> {
    if former.is_empty() {
        return today;
    }
    let mut all = by_unit(today);
    for (unit, own) in former {
        let now = all.remove(unit).unwrap_or_default();
        let is_carried = now.iter().any(|own| own.is_carried);
        let mut own = own.clone();
        for element in &mut own {
            let lift = lifts.iter().find(|lift| lift.element == element.key);
            element.is_carried = !element.is_whole || is_carried || lift.is_some();
            element.hang.by_hand = lift.map_or_else(Vec::new, |lift| lift.points.clone());
            // A file does not have the rooms of its layers.
            let now = now.iter().find(|now| now.key == element.key);
            if let Some(now) = now.filter(|now| is_cut_alike(now, element)) {
                element.hang.spread.clone_from(&now.hang.spread);
            }
        }
        // Nor what stands on it. A dormer of today stands on the element that has most of the parts under it.
        for now in now.iter().filter(|now| !now.hang.dormers.is_empty()) {
            let parts: BTreeSet<&String> = now.parts.iter().collect();
            let known =
                |own: &BuiltElement| own.parts.iter().filter(|key| parts.contains(key)).count();
            let under = own
                .iter_mut()
                .max_by_key(|own| (own.key == now.key, known(own)));
            if let Some(under) = under {
                under.hang.dormers.extend(now.hang.dormers.iter().cloned());
            }
        }
        all.insert(*unit, own);
    }
    all.into_values().flatten().collect()
}

/// Whether two elements reach from the same place to the same one and have the same layers without parts.
fn is_cut_alike(now: &BuiltElement, element: &BuiltElement) -> bool {
    let reaches = |own: &BuiltElement| [Some([own.from, own.to]), own.along];
    let is_near = |a: [f64; 2], b: [f64; 2]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.0);
    let are_near = reaches(now).into_iter().zip(reaches(element));
    let layers = |own: &BuiltElement| own.hang.unmade.len();
    let mut names = now.hang.unmade.iter().zip(&element.hang.unmade);
    layers(now) == layers(element)
        && names.all(|(now, own)| now.material == own.material)
        && are_near.into_iter().all(|ends| match ends {
            (Some(a), Some(b)) => is_near(a, b),
            (a, b) => a.is_none() && b.is_none(),
        })
}

/// What some words became; none for one that became several.
#[derive(Default)]
struct Reworded<'a>(BTreeMap<&'a str, Option<&'a str>>);

impl<'a> Reworded<'a> {
    fn add(&mut self, old: &'a str, new: &'a str) {
        let known = self.0.entry(old).or_insert(Some(new));
        if *known != Some(new) {
            *known = None;
        }
    }

    fn is_changed(&self) -> bool {
        self.0.iter().any(|(old, new)| Some(*old) != *new)
    }

    /// False if nobody can say what became of the word.
    fn apply(&self, word: &mut String) -> bool {
        match self.0.get(word.as_str()) {
            Some(Some(new)) => {
                let new = (*new).to_owned();
                *word = new;
                true
            }
            Some(None) => false,
            None => !self.is_changed(),
        }
    }
}

/// Remembered elements of a unit after a change that only gives it other words. `before` and `after` are what this
/// version makes of it. If that is not all, nothing about them is certain any more.
pub(crate) fn reworded(
    own: &[BuiltElement],
    before: &[BuiltElement],
    after: &[BuiltElement],
) -> Vec<BuiltElement> {
    let mut own = own.to_vec();
    if alike(before, after) {
        return own;
    }
    let is_same = say_the_same(before, after);
    let (mut names, mut said) = (Reworded::default(), Reworded::default());
    for (old, new) in before.iter().zip(after) {
        names.add(title(&old.name), title(&new.name));
        let unmade = old.hang.unmade.iter().zip(&new.hang.unmade);
        for (old, new) in unmade {
            said.add(&old.name, &new.name);
            said.add(&old.material, &new.material);
        }
        for (old, new) in old.hang.filled.iter().zip(&new.hang.filled) {
            said.add(&old.material, &new.material);
        }
    }
    for element in &mut own {
        let mut name = title(&element.name).to_owned();
        let end = element
            .name
            .get(name.len()..)
            .unwrap_or_default()
            .to_owned();
        names.apply(&mut name);
        element.name = name + &end;
        let all: Vec<bool> = words(element).map(|word| said.apply(word)).collect();
        element.is_unsure |= !is_same || all.contains(&false);
    }
    own
}

/// Whether the timbers of a unit are taken apart in another way.
pub(crate) fn is_divided_anew(was: &[BuiltElement], is: &[BuiltElement]) -> bool {
    let own = |elements: &[BuiltElement]| -> BTreeSet<BTreeSet<String>> {
        let own = elements.iter();
        own.map(|own| own.parts.iter().cloned().collect()).collect()
    };
    let is_apart = |elements: &[BuiltElement]| elements.iter().any(|own| !own.is_whole);
    (is_apart(was) || is_apart(is)) && own(was) != own(is)
}

/// That these walls and floors had the elements of an earlier version until now.
pub(crate) fn say_divided_anew(names: &[Message]) -> Option<Message> {
    if names.is_empty() {
        return None;
    }
    let (en, de) = named(names.iter().map(|name| (name.en.clone(), name.de.clone())));
    Some(Message::new(
        format!(
            "This drawing comes from an earlier version of the program, which divided walls and floors in another way. With this change these get new elements: {en}."
        ),
        format!(
            "Die Zeichnung kommt aus einer früheren Version des Programms, die Wände und Decken anders geteilt hat. Mit dieser Änderung bekommen neue Elemente: {de}."
        ),
    ))
}

/// Why an element has no weight and no lifting points, and what to do about it.
pub(crate) fn why_unsure() -> Message {
    Message::new(
        "No weight and no lifting points: this element comes from an earlier version of the program with other rules, and it is not certain what is in it. Choose one of its timbers and type `resetparts rules=yes`: that works it out by the rules of today, and changes by hand stay.",
        "Kein Gewicht und keine Anschlagpunkte: Dieses Element kommt aus einer früheren Version des Programms mit anderen Regeln, und es ist nicht sicher, was dazugehört. Wähle eines seiner Hölzer und gib „rücksetzen regeln=ja“ ein: Das rechnet es nach den heutigen Regeln neu aus, und Handänderungen bleiben.",
    )
}

/// Why nothing happens before somebody says what is to become of the changes by hand.
pub(crate) fn ask_for_handwork() -> Message {
    Message::new(
        "These parts come from an earlier version of the program. Do changes by hand stay? `resetparts rules=yes` works the parts out by the rules of today and leaves the changes. `resetparts rules=no` takes the changes back.",
        "Diese Hölzer kommen aus einer früheren Version des Programms. Bleiben Handänderungen? „rücksetzen regeln=ja“ rechnet die Hölzer nach den heutigen Regeln neu aus und lässt die Änderungen. „rücksetzen regeln=nein“ nimmt die Änderungen zurück.",
    )
}

/// What to say when a drawing is opened: the walls and floors with such elements, and floors with more between their
/// joists than goes in.
pub(crate) fn say_unsure(constructions: &Constructions) -> Vec<Message> {
    let floors = constructions.iter().filter_map(|own| match &own.recipe {
        Recipe::Floor(floor) => too_much_between(floor),
        _ => None,
    });
    let floors = floors.collect::<Vec<_>>();
    say_elements_unsure(constructions)
        .into_iter()
        .chain(floors)
        .collect()
}

fn say_elements_unsure(constructions: &Constructions) -> Option<Message> {
    let mut names: Vec<(String, String)> = Vec::new();
    for construction in constructions.iter() {
        let unsure = construction.elements.iter().filter(|own| own.is_unsure);
        let units: BTreeSet<u32> = unsure.map(|own| own.of.number()).collect();
        let own = units.into_iter().map(|unit| {
            let name = construction.recipe.unit_name(unit);
            (name.en, name.de)
        });
        names.extend(own);
    }
    if names.is_empty() {
        return None;
    }
    let (en, de) = named(names.into_iter());
    Some(Message::new(
        format!(
            "The drawing comes from an earlier version of the program with other rules. What the elements of these weigh and where they are lifted is not certain, so it is not shown: {en}. Choose a timber of each and type `resetparts rules=yes`: that works them out by the rules of today, and changes by hand stay."
        ),
        format!(
            "Die Zeichnung kommt aus einer früheren Version des Programms mit anderen Regeln. Was die Elemente hiervon wiegen und wo sie angeschlagen werden, ist nicht sicher und steht darum nirgends: {de}. Wähle von jeder ein Holz und gib „rücksetzen regeln=ja“ ein: Das rechnet sie nach den heutigen Regeln neu aus, und Handänderungen bleiben."
        ),
    ))
}
