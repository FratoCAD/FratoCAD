//! The number of every element of a wall, a floor or a roof. It is given here and nowhere else: the element list, the
//! sheets, the plans, the window and the assembly of the element all show this one.
//! Specification: `docs/specs/elements.md`, section 1.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use frato_command::{CommandError, Message};
use frato_timber::ElementId;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::assemblies::{Assemblies, Assembly};
use crate::commands::refused;
use crate::constructions::Constructions;
use crate::doc::Doc;
use crate::elements::{BuiltElement, PieceOf};
use crate::former_elements::KnownElements;

/// The highest number an element can have.
const MOST: u32 = 999_999;
/// Longest key of an element that a file may bring.
const MAX_KEY: usize = 200;
/// Most changed numbers that a message names.
const MOST_NAMED: usize = 20;
/// Most numbers that are read from a file.
const MOST_READ: usize = 100_000;

/// The numbers by the keys of the elements ([`BuiltElement::key`]). No two elements have the same one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ElementNumbers {
    by_key: BTreeMap<String, u32>,
    /// The highest one ever given: that of an element that is gone does not come back on another one.
    last: u32,
}

/// What stands lower is put up first, walls before floors, and roofs when all else stands, each as a whole.
pub(crate) fn in_order(a: &BuiltElement, b: &BuiltElement) -> Ordering {
    let is_roof = |own: &BuiltElement| matches!(own.of, PieceOf::Roof(_));
    let height = match (is_roof(a), is_roof(b)) {
        (false, false) => a.hang.origin.z.total_cmp(&b.hang.origin.z),
        (a, b) => a.cmp(&b),
    };
    height.then_with(|| (a.of, a.number).cmp(&(b.of, b.number)))
}

/// What an element is a piece of, by its key: `w1` of `w1/a2`.
fn home(key: &str) -> &str {
    key.split('/').next().unwrap_or(key)
}

fn elements(constructions: &Constructions) -> Vec<&BuiltElement> {
    let mut all: Vec<&BuiltElement> = constructions.iter().flat_map(|own| &own.elements).collect();
    all.sort_by(|a, b| in_order(a, b));
    all
}

/// The assemblies that are an element, with its key: those that hold more than half of its parts and none of another, or
/// more than half and are called like it. The latter are there in a drawing that was divided by older rules, until its wall changes.
fn assemblies_of(constructions: &Constructions, assemblies: &Assemblies) -> BTreeMap<u64, String> {
    if assemblies.iter().next().is_none() {
        return BTreeMap::new();
    }
    let (owner, _) = assemblies.owners();
    let mut held: BTreeMap<u64, Option<&str>> = BTreeMap::new();
    let mut called: BTreeMap<u64, &str> = BTreeMap::new();
    for construction in constructions.iter() {
        for element in &construction.elements {
            let parts = element.parts.iter();
            let parts: Vec<ElementId> = parts.filter_map(|key| construction.part(key)).collect();
            let mut counts: BTreeMap<u64, usize> = BTreeMap::new();
            for assembly in parts.iter().filter_map(|part| owner.get(part)) {
                *counts.entry(*assembly).or_default() += 1;
            }
            for (assembly, count) in counts {
                let own = (2 * count > parts.len()).then_some(element.key.as_str());
                let is_called = |own: &Assembly| own.name == element.name;
                if own.is_some() && assemblies.get(assembly).is_some_and(is_called) {
                    called.insert(assembly, element.key.as_str());
                }
                // A second element in it, or a small part of one, and it is something else.
                let known = held.entry(assembly).or_insert(own);
                if *known != own {
                    *known = None;
                }
            }
        }
    }
    let held = held.into_iter();
    held.filter_map(|(assembly, key)| {
        let key = called.get(&assembly).copied().or(key)?;
        Some((assembly, key.to_owned()))
    })
    .collect()
}

impl ElementNumbers {
    pub fn get(&self, key: &str) -> Option<u32> {
        self.by_key.get(key).copied()
    }

    /// The key of the element of this wall, floor or roof that has the number.
    pub fn key_of(&self, number: u32, unit: &str) -> Option<&str> {
        let mut own = self.by_key.iter();
        let own = own.find(|(key, own)| **own == number && home(key) == unit);
        own.map(|(key, _)| key.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }

    /// All numbers that elements have.
    pub fn all(&self) -> impl Iterator<Item = u32> {
        self.by_key.values().copied()
    }

    /// Gives every element without a number the next one that was never given, in the order in which they are put up. One that takes the place of
    /// another one in the same wall, floor or roof takes its number too.
    fn settle(&mut self, constructions: &Constructions, others: &BTreeSet<u32>) {
        let all = elements(constructions);
        let present: BTreeSet<&str> = all.iter().map(|own| own.key.as_str()).collect();
        let mut free: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
        self.by_key.retain(|key, number| {
            let stays = present.contains(key.as_str());
            if !stays {
                let own = free.entry(home(key).to_owned()).or_default();
                own.insert(*number);
            }
            stays
        });
        let mut taken: BTreeSet<u32> = self.all().chain(others.iter().copied()).collect();
        for element in all {
            if self.by_key.contains_key(&element.key) {
                continue;
            }
            let left = free.get_mut(home(&element.key));
            let left = left.and_then(BTreeSet::pop_first);
            let next = left.filter(|own| !taken.contains(own)).or_else(|| {
                let after = self.last.saturating_add(1)..=MOST;
                let mut all = after.chain(1..=MOST);
                all.find(|own| !taken.contains(own))
            });
            // A drawing cannot hold so many elements.
            let Some(next) = next else { return };
            taken.insert(next);
            self.last = self.last.max(next);
            self.by_key.insert(element.key.clone(), next);
        }
    }

    pub fn from_file(value: &Value) -> Self {
        let mut read = Self::deserialize(value).unwrap_or_default();
        let mut taken = BTreeSet::new();
        let mut left = MOST_READ;
        read.by_key.retain(|key, number| {
            let is_sound = key.len() <= MAX_KEY && (1..=MOST).contains(number) && left > 0;
            left = left.saturating_sub(1);
            is_sound && taken.insert(*number)
        });
        let highest = taken.last().copied().unwrap_or_default();
        read.last = read.last.min(MOST).max(highest);
        read
    }

    pub fn to_file(&self) -> Value {
        if self.is_empty() {
            return Value::Null;
        }
        serde_json::to_value(self).unwrap_or_default()
    }
}

impl Doc {
    /// What a file says of its elements beside their walls, floors and roofs.
    pub fn known_elements(&self) -> KnownElements<'_> {
        KnownElements {
            assemblies: &self.assemblies,
            numbers: &self.element_numbers,
        }
    }

    /// Gives new elements their numbers, and the assembly of each element the number of it.
    pub fn number_elements(&mut self) {
        let mut all = self.constructions.iter();
        if self.element_numbers.is_empty() && all.all(|own| own.elements.is_empty()) {
            return;
        }
        let homes = assemblies_of(&self.constructions, &self.assemblies);
        let others = self.assemblies.iter();
        let others = others.filter(|own| !homes.contains_key(&own.id));
        let others = others.filter(|own| own.prefix.is_empty());
        let others: BTreeSet<u32> = others.filter_map(|own| own.number).collect();
        self.element_numbers.settle(&self.constructions, &others);
        for (assembly, key) in homes {
            let number = self.element_numbers.get(&key);
            if let Some(assembly) = self.assemblies.get_mut(assembly) {
                assembly.number = number;
                assembly.prefix.clear();
            }
        }
    }

    /// Older drawings have the numbers only in the assemblies: an element without one takes that of its assembly. Where
    /// several have the same, the oldest assembly keeps it. The answer names those that have another one now.
    pub fn take_numbers_of_assemblies(&mut self) -> Option<Message> {
        let homes = assemblies_of(&self.constructions, &self.assemblies);
        let mut keepers: BTreeMap<u32, String> = BTreeMap::new();
        let mut taken: BTreeSet<u32> = self.element_numbers.all().collect();
        let mut losers: Vec<(u64, u32)> = Vec::new();
        for (id, key) in &homes {
            let Some(own) = self.assemblies.get(*id) else {
                continue;
            };
            let Some(number) = own.number.filter(|number| *number > 0) else {
                continue;
            };
            if self.element_numbers.get(key).is_some() {
                continue;
            }
            if number <= MOST && taken.insert(number) {
                self.element_numbers.by_key.insert(key.clone(), number);
                keepers.insert(number, own.name.clone());
            } else {
                losers.push((*id, number));
            }
        }
        // Another assembly may have the number of an element. All that have the same one stay equal.
        let others = self.assemblies.iter();
        let others = others.filter(|own| !homes.contains_key(&own.id) && own.prefix.is_empty());
        let others = others.filter_map(|own| Some((own.id, own.number?)));
        let others: Vec<(u64, u32)> = others
            .filter(|(_, number)| keepers.contains_key(number))
            .collect();
        // What stands on paper does not come back on something else.
        let known = self.assemblies.iter().filter_map(|own| own.number);
        let highest = known.filter(|number| *number <= MOST).max();
        let last = self.element_numbers.last.max(highest.unwrap_or_default());
        self.element_numbers.last = last;
        self.number_elements();
        let mut fresh: BTreeMap<u32, u32> = BTreeMap::new();
        for (id, number) in &others {
            let next = *fresh.entry(*number).or_insert_with(|| {
                let next = self.element_numbers.last.saturating_add(1);
                self.element_numbers.last = next.min(MOST);
                next
            });
            if let Some(own) = self.assemblies.get_mut(*id) {
                own.number = Some(next);
            }
        }
        losers.extend(others);
        let changed = losers.iter().filter_map(|(id, old)| {
            let own = self.assemblies.get(*id)?;
            let change = format!("{}: {old} → {}", own.name, own.number?);
            Some(match keepers.get(old) {
                Some(keeper) => format!("{change} ({keeper}: {old})"),
                None => change,
            })
        });
        let more = (losers.len() > MOST_NAMED).then(|| "…".to_owned());
        let list: Vec<String> = changed.take(MOST_NAMED).chain(more).collect();
        let list = list.join(", ");
        (!losers.is_empty()).then(|| {
            Message::new(
                format!("Every element has a number of its own now. These shared one with another and have a new one: {list}. The command sheetcheck names the sheets that show the old one."),
                format!("Jedes Element hat jetzt eine eigene Nummer. Diese teilten sich eine mit einem anderen und haben eine neue: {list}. Der Befehl „blattprüfung“ nennt die Blätter mit der alten."),
            )
        })
    }

    /// The key of the element that each of the assemblies is.
    pub fn elements_by_assembly(&self) -> BTreeMap<u64, String> {
        assemblies_of(&self.constructions, &self.assemblies)
    }

    /// The names on the sheets, including assemblies renamed since the last weighing.
    pub fn element_names(&self) -> BTreeMap<String, String> {
        let homes = self.elements_by_assembly().into_iter();
        let names = homes.filter_map(|(assembly, key)| {
            let name = self.assemblies.get(assembly)?.name.trim();
            (!name.is_empty()).then(|| (key, name.to_owned()))
        });
        names.collect()
    }

    /// Gives the element that an assembly is, or else the assembly itself, a number that no element has.
    pub fn give_number(&mut self, assembly: u64, number: u32) -> Result<(), CommandError> {
        let own = self.elements_by_assembly().remove(&assembly);
        let has_prefix = self.assemblies.get(assembly);
        let has_prefix = has_prefix.is_some_and(|own| !own.prefix.is_empty());
        let numbers = &mut self.element_numbers;
        let mut other = numbers.by_key.iter().filter(|_| !has_prefix);
        let other = other.find(|(key, known)| **known == number && Some(*key) != own.as_ref());
        if let Some((key, _)) = other {
            let mut all = self.constructions.iter().flat_map(|own| &own.elements);
            let name = all.find(|element| element.key == *key);
            let name = name.map_or("", |element| element.name.as_str());
            return Err(refused(
                format!(
                    "The number {number} belongs to the element {name}. Every element has one of its own."
                ),
                format!(
                    "Die Nummer {number} hat schon das Element {name}. Jedes Element hat seine eigene."
                ),
            ));
        }
        match own {
            Some(_) if !(1..=MOST).contains(&number) => Err(refused(
                format!("An element can have a number from 1 to {MOST}."),
                format!("Ein Element kann eine Nummer von 1 bis {MOST} haben."),
            )),
            Some(key) => {
                numbers.last = numbers.last.max(number);
                numbers.by_key.insert(key, number);
                Ok(())
            }
            None => {
                if let Some(assembly) = self.assemblies.get_mut(assembly) {
                    assembly.number = Some(number);
                }
                Ok(())
            }
        }
    }

    /// Numbers all elements anew from `start` in the order in which they are put up.
    pub fn renumber_elements(&mut self, start: u32) {
        self.element_numbers = ElementNumbers {
            by_key: BTreeMap::new(),
            last: start.clamp(1, MOST) - 1,
        };
        self.number_elements();
    }
}

/// Numbers as they stand on a sheet of several elements: `3, 5–8`.
pub(crate) fn in_short(numbers: &BTreeSet<u32>) -> String {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for number in numbers {
        match runs.last_mut() {
            Some((_, last)) if last.saturating_add(1) == *number => *last = *number,
            _ => runs.push((*number, *number)),
        }
    }
    let runs = runs.into_iter().map(|(first, last)| match last - first {
        0 => first.to_string(),
        1 => format!("{first}, {last}"),
        _ => format!("{first}–{last}"),
    });
    runs.collect::<Vec<_>>().join(", ")
}

/// The line under a plan of several elements that says which number belongs to which.
pub(crate) fn legend(elements: &[(u32, String)]) -> Message {
    let all = elements
        .iter()
        .map(|(number, name)| format!("{number} {name}"));
    let all = all.collect::<Vec<_>>().join(", ");
    Message::new(
        format!("Elements, with the numbers of the element list: {all}"),
        format!("Elemente mit den Nummern der Elementliste: {all}"),
    )
}
