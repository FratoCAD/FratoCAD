//! The numbers that kept plans name. What was changed by hand on a plan hangs on the number of a wall, an opening or
//! the like. If that is gone, nothing new gets its number, or the change would go over to the new thing.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::floor_elements::joint_in;

/// Which numbers the kept plans name. They are found out anew before every change of the drawing, and what is worked
/// out for that change counts on from them.
#[derive(Debug, Clone, Default)]
pub(crate) struct Named {
    constructions: BTreeSet<u64>,
    assemblies: BTreeSet<u64>,
    /// The highest one of each kind, as [`Recipe::numbers`](crate::recipe::Recipe::numbers) calls it, and of what is in
    /// a roof.
    highest: BTreeMap<&'static str, u32>,
    /// The highest joint of a wall, a floor or a roof, by the letter and the number of its element keys.
    joints: BTreeMap<(char, u32), u32>,
}

/// It says something about the plans. Constructions are no others because of it.
impl PartialEq for Named {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// The kinds that are counted by their number alone.
const KINDS: [&str; 8] = [
    "wall",
    "roof",
    "floor",
    "stair",
    "canopy",
    "railing",
    "timberwall",
    "opening",
];

/// Nobody counted that far. A damaged file that names a higher number would leave none for what is new.
const LAST: u32 = 1_000_000_000;

impl Named {
    pub fn construction(&mut self, id: u64) {
        if id <= u64::from(LAST) {
            self.constructions.insert(id);
        }
    }

    pub fn assembly(&mut self, id: u64) {
        if id <= u64::from(LAST) {
            self.assemblies.insert(id);
        }
    }

    /// A unit of a construction by its kind and number. Windows are counted with the openings in walls.
    pub fn unit(&mut self, kind: &str, number: u32) {
        let kind = if kind == "window" { "opening" } else { kind };
        let known = KINDS.iter().find(|known| **known == kind);
        if let Some(kind) = known {
            self.add(kind, number);
        }
    }

    fn add(&mut self, kind: &'static str, number: u32) {
        if number <= LAST {
            let highest = self.highest.entry(kind).or_default();
            *highest = number.max(*highest);
        }
    }

    /// The key of an element of a wall, a floor or a roof, such as `w3/j2`.
    pub fn element(&mut self, key: &str) {
        let mut steps = key.split(['/', '_']);
        let home = steps.next().and_then(|home| {
            let letter = home.chars().next()?;
            let number = home.strip_prefix(letter)?.parse::<u32>().ok()?;
            Some((letter, number))
        });
        let Some((letter, number)) = home else {
            return;
        };
        match letter {
            'w' => self.add("wall", number),
            'f' => self.add("floor", number),
            'r' => self.add("roof", number),
            _ => return,
        }
        for joint in steps.filter_map(joint_in).filter(|joint| *joint <= LAST) {
            let highest = self.joints.entry((letter, number)).or_default();
            *highest = joint.max(*highest);
        }
    }

    /// The key of something on a plan. The pieces with a number in them are made in `ground_plan/`.
    pub fn thing(&mut self, key: &str) {
        let number = |text: &str| text.parse::<u32>().ok();
        for step in key.split('/') {
            let step = match step.strip_prefix("height-") {
                Some(rest) => rest.split_once('-').map_or("", |(_, room)| room),
                None => step,
            };
            if let Some(key) = step.strip_prefix("element-") {
                self.element(key);
            } else if let Some((wall, opening)) = step
                .strip_prefix("opening-")
                .and_then(|rest| rest.split_once('-'))
            {
                number(wall)
                    .into_iter()
                    .for_each(|own| self.add("wall", own));
                let opening = number(opening).into_iter();
                opening.for_each(|own| self.add("opening", own));
            } else if let Some((floor, opening)) = step
                .strip_prefix("hole-")
                .and_then(|rest| rest.split_once('-'))
            {
                let floor = number(floor).into_iter();
                floor.for_each(|own| self.add("floor", own));
                let opening = number(opening).into_iter();
                opening.for_each(|own| self.add("floor opening", own));
            } else if let Some(walls) = step
                .strip_prefix("room-")
                .or_else(|| step.strip_prefix("wall-"))
                .or_else(|| step.strip_prefix("across-up-"))
                .or_else(|| step.strip_prefix("across-right-"))
                .or_else(|| step.strip_prefix("storey-"))
                .or_else(|| step.strip_prefix("building-"))
            {
                // Many of them are written as `1to44`.
                let walls = walls.split('-').flat_map(|own| own.split("to"));
                let walls = walls.filter_map(number);
                walls.for_each(|own| self.add("wall", own));
            } else if let Some(own) = step.strip_prefix("roof-window-").and_then(number) {
                self.add("roof opening", own);
            } else if let Some(own) = step.strip_prefix("dormer-").and_then(number) {
                self.add("dormer", own);
            } else if let Some(roof) = step.strip_prefix("pitch-") {
                let (roof, rest) = roof.split_once('-').unwrap_or((roof, ""));
                (number(roof).into_iter()).for_each(|own| self.add("roof", own));
                let dormer = rest.strip_prefix("dormer-");
                let dormer = dormer.map(|own| own.split('-').next().unwrap_or_default());
                let dormer = dormer.and_then(number).into_iter();
                dormer.for_each(|own| self.add("dormer", own));
            } else if let Some(roof) = step
                .strip_prefix("eaves-")
                .and_then(|roof| roof.split('-').next())
                .or_else(|| step.strip_prefix("ridge-"))
                .or_else(|| step.strip_prefix("thick-"))
            {
                (number(roof).into_iter()).for_each(|own| self.add("roof", own));
            } else if let Some(floor) = step
                .split('+')
                .find_map(|own| own.strip_prefix("floor-"))
                .and_then(|own| own.split('-').next())
            {
                (number(floor).into_iter()).for_each(|own| self.add("floor", own));
            } else if let Some(own) = step.strip_prefix("stair-").and_then(number) {
                self.construction(own.into());
            }
        }
    }

    pub fn has_construction(&self, id: u64) -> bool {
        self.constructions.contains(&id)
    }

    pub fn has_assembly(&self, id: u64) -> bool {
        self.assemblies.contains(&id)
    }

    pub fn last_construction(&self) -> u64 {
        self.constructions.last().copied().unwrap_or(0)
    }

    /// The highest number of this kind on the plans, or 0.
    pub fn highest(&self, kind: &str) -> u32 {
        self.highest.get(kind).copied().unwrap_or(0)
    }

    pub fn highest_joint(&self, letter: char, number: u32) -> u32 {
        self.joints.get(&(letter, number)).copied().unwrap_or(0)
    }

    /// The highest numbers by their kind.
    pub fn numbers(&self) -> impl Iterator<Item = (&'static str, u32)> {
        self.highest.iter().map(|(kind, number)| (*kind, *number))
    }
}

/// Shared by all that is worked out for one change.
pub(crate) type AllNamed = Arc<Named>;
