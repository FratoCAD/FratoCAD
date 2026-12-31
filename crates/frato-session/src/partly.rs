//! Walls of another version of the program that stay as they are while others in the same construction change. Only a
//! wall that really changes is worked out anew, those whose corner it touches, and those that would clash with one of
//! these; for these it is said how many of
//! their parts became others only because this version has other rules. See `former.rs` and
//! `docs/specs/constructions.md`, section 5.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{Language, Message, plural};
use frato_geom::{Aabb, Frame};

use crate::aged::Aged;
use crate::checks::boxes_meet;
use crate::constructions::{Made, named};
use crate::former::Former;
use crate::recipe::{Built, BuiltPart, Recipe};
use crate::wall_plan::{WallPlan, touch};

/// Walls with parts of another version, as they were before a change.
pub(crate) struct Old<'a> {
    pub plan: &'a WallPlan,
    /// What the other version made, and what this one makes of the same values.
    pub was: Built,
    pub today: Built,
    pub made: &'a Made,
    pub former: &'a Former,
    /// Those of which parts are moved or set back.
    pub meant: BTreeSet<u32>,
}

/// By kind and number: what the wall or floor is called, and how many of its parts changed only because of other rules.
pub(crate) type Counts = BTreeMap<(&'static str, u32), (Message, usize)>;

type Places<'a> = BTreeMap<&'a str, &'a BuiltPart>;

/// The parts of each wall.
fn by_wall<'a>(plan: &WallPlan, built: &'a Built) -> HashMap<u32, Places<'a>> {
    let mut walls: HashMap<u32, Places> = HashMap::new();
    for part in &built.parts {
        if let Some(wall) = plan.wall_of(&part.key) {
            walls.entry(wall).or_default().insert(&part.key, part);
        }
    }
    walls
}

/// So many parts are not in both, or not at the same place and of the same shape.
fn differences(one: Option<&Places>, other: Option<&Places>) -> usize {
    let empty = Places::new();
    let (one, other) = (one.unwrap_or(&empty), other.unwrap_or(&empty));
    let is_same = |key: &&str| {
        one.get(*key).zip(other.get(*key)).is_some_and(|(a, b)| {
            let (a, b) = (&a.element, &b.element);
            (a.frame, &a.kind) == (b.frame, &b.kind)
        })
    };
    let keys: BTreeSet<&str> = one.keys().chain(other.keys()).copied().collect();
    keys.iter().filter(|key| !is_same(key)).count()
}

/// Every two walls that meet, in both orders.
fn touching(plan: &WallPlan) -> impl Iterator<Item = (u32, u32)> {
    let set = &plan.set;
    set.walls.iter().flat_map(move |wall| {
        let near = set.walls.iter().filter(|other| other.id != wall.id);
        let near = near.filter(|other| touch(wall, other, set.junction_tolerance.max(1.0)));
        near.map(|other| (wall.id.0, other.id.0))
    })
}

/// Whether some parts of two walls would lie in each other if the first were made by the rules of today and the other
/// left as it was. What does so by the rules of either version is as they want it, such as timbers that are cut there.
fn clash(anew: [Option<&Places>; 2], was: [Option<&Places>; 2]) -> bool {
    type Boxes<'a> = HashMap<&'a str, (&'a Frame, Aabb)>;
    fn boxes<'a>(places: Option<&Places<'a>>) -> Boxes<'a> {
        let parts = places.into_iter().flatten();
        let boxes = parts.filter_map(|(key, part)| {
            let element = &part.element;
            Some((*key, (&element.frame, element.own_bounds()?)))
        });
        boxes.collect()
    }
    let ([one, other], [one_was, other_was]) = (anew.map(boxes), was.map(boxes));
    let meet = |one: &Boxes, other: &Boxes, (a, b): (&str, &str)| {
        let both = one.get(a).zip(other.get(b));
        both.is_some_and(|(a, b)| boxes_meet((a.0, &a.1), (b.0, &b.1)))
    };
    let mut pairs = one
        .keys()
        .flat_map(|a| other_was.keys().map(move |b| (*a, *b)));
    pairs.any(|pair| {
        meet(&one, &other_was, pair)
            && !meet(&one, &other, pair)
            && !meet(&one_was, &other_was, pair)
    })
}

/// Walls that would clash with one that is worked out anew if they stayed as they are go along, and so on from there.
fn along(plan: &WallPlan, next: &HashMap<u32, Places>, olds: &[&Old], anew: &mut BTreeSet<u32>) {
    let was: Vec<HashMap<u32, Places>> = olds.iter().map(|o| by_wall(o.plan, &o.was)).collect();
    let was = |wall: u32| was.iter().find_map(|walls| walls.get(&wall));
    let pairs: Vec<(u32, u32)> = touching(plan).collect();
    let mut left: Vec<u32> = anew.iter().copied().collect();
    while let Some(wall) = left.pop() {
        for (_, other) in pairs.iter().filter(|(one, _)| *one == wall) {
            let both = [next.get(&wall), next.get(other)];
            if !anew.contains(other) && clash(both, [was(wall), was(*other)]) {
                anew.insert(*other);
                left.push(*other);
            }
        }
    }
}

/// What the walls of `plan` become after a change: `next` is what this version makes of all of them. Those that the
/// change has nothing to do with stay as they were. Also gives back what to remember of these, and counts what else
/// changed of the others.
pub(crate) fn partly(
    plan: &WallPlan,
    mut next: Built,
    olds: &[&Old],
    (counts, aged): (&mut Counts, &mut Aged),
) -> (Built, Former) {
    let is_known = |wall: u32| olds.iter().any(|old| old.plan.wall(wall).is_some());
    let own = plan.set.walls.iter().map(|wall| wall.id.0);
    let mut changed: BTreeSet<u32> = own.filter(|wall| !is_known(*wall)).collect();
    {
        let after = by_wall(plan, &next);
        for old in olds {
            changed.extend(&old.meant);
            let before = by_wall(old.plan, &old.today);
            for wall in &old.plan.set.walls {
                let wall = wall.id.0;
                if differences(before.get(&wall), after.get(&wall)) > 0 {
                    changed.insert(wall);
                }
            }
            // It may be taken apart by other rules although its parts stay what they are.
            changed.extend((old.former).redivided(&old.today.elements, &next.elements));
        }
    }
    let mut anew = changed.clone();
    for plan in olds.iter().map(|old| old.plan).chain([plan]) {
        for (wall, other) in touching(plan) {
            if changed.contains(&wall) {
                anew.insert(other);
            }
        }
    }
    along(plan, &by_wall(plan, &next), olds, &mut anew);

    let mut former = Former::default();
    let mut stay: Vec<Built> = Vec::new();
    for old in olds {
        let (was, today) = (by_wall(old.plan, &old.was), by_wall(old.plan, &old.today));
        for wall in old.plan.set.walls.iter().map(|wall| wall.id.0) {
            let count = differences(was.get(&wall), today.get(&wall));
            if count > 0 && anew.contains(&wall) && plan.wall(wall).is_some() {
                let name = |language| plan.wall_name(wall, language);
                let name = Message::new(name(Language::English), name(Language::German));
                counts.insert(("wall", wall), (name, count));
            }
        }
        let is_kept = |key: &str| {
            let wall = old.plan.wall_of(key);
            wall.is_some_and(|wall| plan.wall(wall).is_some() && !anew.contains(&wall))
        };
        let is_anew = |key: &str| {
            let wall = old.plan.wall_of(key);
            wall.is_some_and(|wall| anew.contains(&wall))
        };
        aged.add(&old.was, &old.today, old.made, is_anew);
        let words = (old.today.clone(), next.clone());
        let (mut own, mut left) =
            old.former
                .reworded(old.was.clone(), words, old.made, &plan.lifts);
        own.only(is_kept, is_kept);
        let walls = plan.set.walls.iter().map(|wall| wall.id.0);
        let left_alone = walls.filter(|wall| !anew.contains(wall)).collect();
        left.retain(|key| old.plan.wall_of(key), &left_alone);
        former.append(left);
        stay.push(own);
    }
    let kept = |key: &str| {
        let wall = plan.wall_of(key);
        wall.is_none_or(|wall| anew.contains(&wall))
    };
    let shown = (
        std::mem::take(&mut next.elements),
        std::mem::take(&mut next.outlines),
    );
    next.only(kept, kept);
    for own in stay {
        next.append(Built {
            notes: Vec::new(),
            said_once: Vec::new(),
            ..own
        });
    }
    (next.elements, next.outlines) = (former.shown(shown.0, &plan.lifts), shown.1);
    (next, former)
}

/// Which walls and floors were worked out by other rules than the ones they had, and how much of them that changed.
pub(crate) fn say(counts: &Counts) -> Option<Message> {
    if counts.is_empty() {
        return None;
    }
    let (en, de) = named(counts.values().map(|(name, count)| {
        (
            format!("{} ({count} {})", name.en, plural(*count, "part", "parts")),
            format!("{} ({count} {})", name.de, plural(*count, "Teil", "Teile")),
        )
    }));
    Some(Message::new(
        format!(
            "This drawing comes from another version of the program with other rules. With this change these also got parts by the rules of today: {en}. All others stay as they were."
        ),
        format!(
            "Die Zeichnung kommt aus einer anderen Version des Programms mit anderen Regeln. Mit dieser Änderung haben auch Teile nach den heutigen Regeln bekommen: {de}. Alles andere bleibt, wie es war."
        ),
    ))
}

/// Counts the same for a floor or a roof, which is worked out as a whole.
pub(crate) fn count_whole(recipe: &Recipe, was: &Built, today: &Built, counts: &mut Counts) {
    fn places(built: &Built) -> Places<'_> {
        let parts = built.parts.iter();
        parts.map(|part| (part.key.as_str(), part)).collect()
    }
    let count = differences(Some(&places(was)), Some(&places(today)));
    for unit in recipe.units() {
        if count > 0 {
            counts.insert((recipe.kind(), unit), (recipe.unit_name(unit), count));
        }
    }
}
