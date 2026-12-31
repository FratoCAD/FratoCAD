use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet};

use crate::error::{ListError, Result};
use crate::identity::{IdentitySettings, clusters};
use crate::part::PartInput;

/// How parts that need a new number are put in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NumberOrder {
    /// Group, then section (rectangular, round, panel; then dimensions), then length, ascending.
    #[default]
    GroupSectionLength,
    /// Lowest element id first.
    ElementId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NumberingSettings {
    /// The first number given out.
    pub start: u32,
    /// Every group counts from `start` again; the same number may then occur in several groups.
    pub restart_per_group: bool,
    pub order: NumberOrder,
    /// New parts take the lowest free number (also gaps left by deleted parts). If false they
    /// continue after the highest number in use.
    pub fill_gaps: bool,
    pub identity: IdentitySettings,
    /// Numbers given by hand, by element. They stay as they are, also on parts that differ. No other
    /// part gets one of them, but for those equal to its holder that have none of their own.
    pub by_hand: BTreeMap<u64, u32>,
}

impl Default for NumberingSettings {
    fn default() -> Self {
        Self {
            start: 1,
            restart_per_group: false,
            order: NumberOrder::default(),
            fill_gaps: true,
            identity: IdentitySettings::default(),
            by_hand: BTreeMap::new(),
        }
    }
}

/// Equal parts, by who gives them their number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shared {
    pub members: Vec<u64>,
    /// The number they were given by hand.
    pub given: Option<u32>,
    /// For those without: the number that most of their equals were given, or the lowest of several.
    pub like: Option<u32>,
}

/// Splits a class of equal parts into those with the same number by hand and all others.
pub fn split_by_hand(members: &[u64], by_hand: &BTreeMap<u64, u32>) -> Vec<Shared> {
    let mut given: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
    let mut rest = Vec::new();
    for id in members {
        match by_hand.get(id) {
            Some(number) => given.entry(*number).or_default().push(*id),
            None => rest.push(*id),
        }
    }
    let most = given
        .iter()
        .max_by_key(|(n, ids)| (ids.len(), Reverse(**n)));
    let like = most.map(|(number, _)| *number);
    let mut all: Vec<Shared> = Vec::with_capacity(given.len() + 1);
    if !rest.is_empty() {
        all.push(Shared {
            members: rest,
            given: None,
            like,
        });
    }
    all.extend(given.into_iter().map(|(number, members)| Shared {
        members,
        given: Some(number),
        like: None,
    }));
    all
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Assignment {
    pub element: u64,
    pub number: u32,
}

/// Equal elements that share one number. The same number may stand on several of these: by hand, or because
/// a part was changed after it was numbered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartClass {
    /// Empty unless numbering restarts per group.
    pub group: String,
    pub number: u32,
    /// Sorted by id.
    pub elements: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conflict {
    /// One number sat on parts that are not identical. The largest group keeps it (ties: the group
    /// with the lowest element id); the others were renumbered.
    NumberOnDifferentParts {
        group: String,
        number: u32,
        kept: Vec<u64>,
        renumbered: Vec<u64>,
    },
    /// Identical parts carried different numbers; they now share `number`.
    IdenticalPartsDiffer {
        group: String,
        number: u32,
        renumbered: Vec<u64>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Numbering {
    /// One per element, sorted by element id.
    pub assignments: Vec<Assignment>,
    /// Sorted by group, then number.
    pub classes: Vec<PartClass>,
    pub conflicts: Vec<Conflict>,
}

impl Numbering {
    pub fn number_of(&self, element: u64) -> Option<u32> {
        self.assignments
            .binary_search_by_key(&element, |a| a.element)
            .ok()
            .and_then(|i| self.assignments.get(i))
            .map(|a| a.number)
    }
}

struct Class {
    /// Which of the groups of equal parts this is, or is a piece of.
    equal: usize,
    members: Vec<usize>, // indices into parts, sorted by id
    namespace: String,
    min_id: u64,
    given: Option<u32>,
    like: Option<u32>,
}

/// Gives every part a number. Identical parts share one; numbers that are still valid are kept;
/// the result does not depend on the order of `parts`.
pub fn number(parts: &[PartInput], settings: &NumberingSettings) -> Result<Numbering> {
    let id_of = |i: usize| parts.get(i).map_or(0, |p| p.id);
    let mut classes: Vec<Class> = Vec::new();
    for (equal, members) in clusters(parts, &settings.identity)?.into_iter().enumerate() {
        let mut by_group: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for &m in &members {
            let group = parts.get(m).map_or("", |part| part.group.as_str());
            let group = if settings.restart_per_group {
                group
            } else {
                ""
            };
            by_group.entry(group).or_default().push(m);
        }
        for (group, members) in by_group {
            let place: BTreeMap<u64, usize> = members.iter().map(|&m| (id_of(m), m)).collect();
            let ids: Vec<u64> = place.keys().copied().collect();
            for shared in split_by_hand(&ids, &settings.by_hand) {
                let members = shared.members.iter();
                classes.push(Class {
                    equal,
                    min_id: shared.members.first().copied().unwrap_or(0),
                    members: members.filter_map(|id| place.get(id).copied()).collect(),
                    namespace: group.to_owned(),
                    given: shared.given,
                    like: shared.like,
                });
            }
        }
    }
    classes.sort_by_key(|c| c.min_id);

    let mut by_namespace: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, class) in classes.iter().enumerate() {
        by_namespace
            .entry(class.namespace.as_str())
            .or_default()
            .push(i);
    }

    let mut result = Numbering::default();
    for (namespace, class_ids) in by_namespace {
        let numbers = number_namespace(
            parts,
            &classes,
            &class_ids,
            settings,
            namespace,
            &mut result.conflicts,
        )?;
        // A part without a number that takes the one of its equals is one of them.
        let mut merged: BTreeMap<(u32, usize), Vec<u64>> = BTreeMap::new();
        for (&ci, number) in class_ids.iter().zip(numbers) {
            let Some(class) = classes.get(ci) else {
                continue;
            };
            let elements = merged.entry((number, class.equal)).or_default();
            for element in class.members.iter().map(|&m| id_of(m)) {
                result.assignments.push(Assignment { element, number });
                elements.push(element);
            }
        }
        for ((number, _), mut elements) in merged {
            elements.sort_unstable();
            result.classes.push(PartClass {
                group: namespace.to_owned(),
                number,
                elements,
            });
        }
    }
    result.assignments.sort_by_key(|a| a.element);
    result
        .classes
        .sort_by(|a, b| (&a.group, a.number).cmp(&(&b.group, b.number)));
    Ok(result)
}

fn number_namespace(
    parts: &[PartInput],
    classes: &[Class],
    class_ids: &[usize],
    settings: &NumberingSettings,
    namespace: &str,
    conflicts: &mut Vec<Conflict>,
) -> Result<Vec<u32>> {
    let class_at = |slot: usize| class_ids.get(slot).and_then(|&ci| classes.get(ci));
    let existing = |slot: usize| -> Vec<(u64, u32)> {
        class_at(slot)
            .map(|c| {
                c.members
                    .iter()
                    .filter_map(|&m| parts.get(m))
                    .filter_map(|p| {
                        p.part_number
                            .filter(|n| *n >= settings.start)
                            .map(|n| (p.id, n))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let size = |slot: usize| class_at(slot).map_or(0, |c| c.members.len());
    let min_id = |slot: usize| class_at(slot).map_or(0, |c| c.min_id);

    // Strongest class first: most parts, then lowest element id.
    let mut priority: Vec<usize> = (0..class_ids.len()).collect();
    priority.sort_by_key(|&s| (Reverse(size(s)), min_id(s)));

    let given = |slot: usize| class_at(slot).and_then(|c| c.given);
    let like = |slot: usize| class_at(slot).and_then(|c| c.like);
    let mut chosen: Vec<Option<u32>> = (0..class_ids.len()).map(given).collect();
    let mut owner: BTreeMap<u32, usize> = BTreeMap::new();
    for &slot in &priority {
        if let Some(number) = given(slot) {
            owner.entry(number).or_insert(slot);
        }
    }
    let reserved: BTreeSet<u32> = settings.by_hand.values().copied().collect();
    for &slot in priority.iter().filter(|&&slot| given(slot).is_none()) {
        let mut tally: BTreeMap<u32, usize> = BTreeMap::new();
        for (_, n) in existing(slot) {
            *tally.entry(n).or_default() += 1;
        }
        let mut options: Vec<(u32, usize)> = tally.into_iter().collect();
        options.sort_by_key(|&(n, count)| (Reverse(count), n));
        let own = options
            .iter()
            .map(|(n, _)| *n)
            .find(|n| like(slot) == Some(*n) || !(owner.contains_key(n) || reserved.contains(n)));
        if let Some(number) = own.or_else(|| like(slot)) {
            owner.entry(number).or_insert(slot);
            if let Some(c) = chosen.get_mut(slot) {
                *c = Some(number);
            }
        }
    }

    // Report what was in the way.
    let mut holders: BTreeMap<u32, BTreeSet<usize>> = BTreeMap::new();
    for slot in 0..class_ids.len() {
        for (_, n) in existing(slot) {
            holders.entry(n).or_default().insert(slot);
        }
    }
    for (n, slots) in &holders {
        if slots.len() > 1 {
            let kept = owner
                .get(n)
                .map(|&s| ids_of(parts, classes, class_ids, s))
                .unwrap_or_default();
            let mut renumbered: Vec<u64> = slots
                .iter()
                .filter(|&&s| chosen.get(s).copied().flatten() != Some(*n))
                .flat_map(|&s| {
                    existing(s)
                        .into_iter()
                        .filter(|(_, m)| m == n)
                        .map(|(id, _)| id)
                })
                .collect();
            // By hand it may sit on parts that differ.
            if renumbered.is_empty() {
                continue;
            }
            renumbered.sort_unstable();
            conflicts.push(Conflict::NumberOnDifferentParts {
                group: namespace.to_owned(),
                number: *n,
                kept,
                renumbered,
            });
        }
    }
    for slot in 0..class_ids.len() {
        let distinct: BTreeSet<u32> = existing(slot).into_iter().map(|(_, n)| n).collect();
        if distinct.len() > 1
            && let Some(Some(number)) = chosen.get(slot)
        {
            let mut renumbered: Vec<u64> = existing(slot)
                .into_iter()
                .filter(|(_, n)| n != number)
                .map(|(id, _)| id)
                .collect();
            renumbered.sort_unstable();
            conflicts.push(Conflict::IdenticalPartsDiffer {
                group: namespace.to_owned(),
                number: *number,
                renumbered,
            });
        }
    }

    // New numbers, in the requested order.
    let mut fresh: Vec<usize> = (0..class_ids.len())
        .filter(|&s| chosen.get(s).copied().flatten().is_none())
        .collect();
    fresh.sort_by(|&a, &b| compare_for_numbering(parts, class_at(a), class_at(b), settings.order));
    let mut used: BTreeSet<u32> = owner.keys().copied().chain(reserved).collect();
    let mut next = if settings.fill_gaps {
        settings.start
    } else {
        used.last()
            .map_or(settings.start, |&m| m.saturating_add(1).max(settings.start))
    };
    for slot in fresh {
        while used.contains(&next) {
            next = next.checked_add(1).ok_or(ListError::NumberOverflow)?;
        }
        used.insert(next);
        if let Some(c) = chosen.get_mut(slot) {
            *c = Some(next);
        }
        next = next.checked_add(1).ok_or(ListError::NumberOverflow)?;
    }
    Ok(chosen
        .into_iter()
        .map(|c| c.unwrap_or(settings.start))
        .collect())
}

fn ids_of(parts: &[PartInput], classes: &[Class], class_ids: &[usize], slot: usize) -> Vec<u64> {
    let mut ids: Vec<u64> = class_ids
        .get(slot)
        .and_then(|&ci| classes.get(ci))
        .map(|c| {
            c.members
                .iter()
                .filter_map(|&m| parts.get(m))
                .map(|p| p.id)
                .collect()
        })
        .unwrap_or_default();
    ids.sort_unstable();
    ids
}

fn compare_for_numbering(
    parts: &[PartInput],
    a: Option<&Class>,
    b: Option<&Class>,
    order: NumberOrder,
) -> Ordering {
    let (Some(a), Some(b)) = (a, b) else {
        return Ordering::Equal;
    };
    let by_id = a.min_id.cmp(&b.min_id);
    if order == NumberOrder::ElementId {
        return by_id;
    }
    let rep = |c: &Class| c.members.first().and_then(|&m| parts.get(m));
    let (Some(pa), Some(pb)) = (rep(a), rep(b)) else {
        return by_id;
    };
    let (ka, kb) = (pa.section.key(), pb.section.key());
    pa.group
        .cmp(&pb.group)
        .then(ka.0.cmp(&kb.0))
        .then(ka.1.total_cmp(&kb.1))
        .then(ka.2.total_cmp(&kb.2))
        .then(pa.length.total_cmp(&pb.length))
        .then(by_id)
}
