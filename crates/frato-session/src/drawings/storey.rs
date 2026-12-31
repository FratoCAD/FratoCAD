//! Which storey a kept plan shows if nobody named that. By its number from below it would be another one as soon as walls
//! stand under it, so the plan remembers the walls that stand in it. After every change its number, or its name if it got
//! one, and the title are brought up to date.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::Message;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::stored::Drawing;
use crate::doc::Doc;
use crate::one_level::{PLAN, storey_height};
use crate::plan_sheets::{PrintedPlan, Request, Scope};
use crate::recipe::Recipe;
use crate::rooms::storeys_of;
use crate::storey_names::Levels;

/// Under this name it stands in what the plan was asked for.
pub(super) const HELD: &str = "storey";
/// Without any of its walls a storey is the one that begins so near to where it did, in mm.
const NEAR: f64 = 500.0;

// Ordinary wall numbers occupy the whole u32 range. A half-timber wall counts once,
// no matter how many sides it has. Both ranges fit in the existing array of numbers.
const TIMBER: u64 = 1 << 32;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Held {
    walls: BTreeSet<u64>,
    /// Where the lowest of them stands.
    foot: f64,
    /// How the plan is called after it, unless somebody calls it something else.
    title: String,
}

/// A storey with a ground plan, as it is now.
pub(crate) struct Storey {
    name: Message,
    pub(crate) scope: Scope,
    walls: BTreeMap<u64, f64>,
    foot: f64,
}

impl Storey {
    pub(super) fn has(&self, scope: &Scope, wall: u32) -> bool {
        &self.scope == scope && self.walls.contains_key(&u64::from(wall))
    }

    pub(crate) fn title(&self, german: bool) -> String {
        if german {
            format!("Grundriss {}", self.name.de)
        } else {
            format!("Ground plan {}", self.name.en)
        }
    }
}

/// Those on which walls stand.
pub(crate) fn storeys_now(doc: &Doc) -> Vec<Storey> {
    let levels = Levels::of(doc);
    let mut all: Vec<Storey> = Vec::new();
    for (name, scope) in storeys_of(doc) {
        all.push(Storey {
            name,
            scope,
            walls: BTreeMap::new(),
            foot: f64::MAX,
        });
    }
    let mut add = |name: &str, id, foot| {
        let scope = if name.is_empty() {
            Scope::Level(levels.at(foot))
        } else {
            Scope::Storey(name.to_owned())
        };
        if let Some(own) = all.iter_mut().find(|own| own.scope == scope) {
            own.walls.insert(id, foot);
            own.foot = own.foot.min(foot);
        }
    };
    let mut bought = None;
    for construction in doc.constructions.iter() {
        match &construction.recipe {
            Recipe::Walls(plan) => {
                for wall in &plan.set.walls {
                    add(&wall.storey, u64::from(wall.id.0), storey_height(wall));
                }
            }
            Recipe::Timberwall(wall) => {
                let bought = bought.get_or_insert_with(|| doc.bought());
                if construction.parts().any(|(_, id)| doc.is_built(id, bought)) {
                    add(&wall.storey, TIMBER | u64::from(wall.number), wall.base);
                }
            }
            _ => {}
        }
    }
    all.retain(|own| !own.walls.is_empty());
    all
}

impl Doc {
    /// Lets the kept plans of storeys without a name show what they showed before a change.
    pub fn plans_follow_storeys(&mut self) {
        let prints = self.printed_plans.values().any(PrintedPlan::is_ground);
        if self.drawings.have_levels() || prints {
            let storeys = storeys_now(self);
            self.drawings.follow(&storeys);
            if prints {
                self.follow_prints(&storeys);
            }
        }
    }
}

impl Doc {
    /// Only evidence already in the file. In particular, opening never draws a plan.
    pub(crate) fn recover_ground_prints(&mut self) {
        if !self.printed_plans.values().any(PrintedPlan::is_ground) {
            return;
        }
        let all = storeys_now(self);
        let mut scopes = BTreeSet::new();
        let mut by_language = BTreeMap::<_, BTreeSet<_>>::new();
        for print in self
            .printed_plans
            .values()
            .filter(|print| print.is_ground())
        {
            if let Ok(request) = Request::deserialize(&print.request) {
                if let Scope::Level(level) = request.scope {
                    by_language.entry(request.german).or_default().insert(level);
                }
                scopes.insert(request.scope);
            }
        }
        let complete = |german| {
            by_language
                .get(&german)
                .is_some_and(|levels| levels.iter().copied().eq(0..all.len()))
                && all.iter().all(|own| matches!(own.scope, Scope::Level(_)))
        };
        for print in self
            .printed_plans
            .values_mut()
            .filter(|print| print.needs_storey())
        {
            let Ok(request) = Request::deserialize(&print.request) else {
                continue;
            };
            match request.scope {
                Scope::Storey(_) => {}
                Scope::Level(_) if scopes.len() == 1 && all.len() == 1 => {
                    if let Some(only) = all.first()
                        && let Some(map) = print.request.as_object_mut()
                    {
                        map.insert("scope".to_owned(), serde_json::json!(only.scope));
                    }
                }
                Scope::Level(_) if complete(request.german) => {}
                _ => continue,
            }
            follow(&mut print.request, &all);
        }
        self.follow_prints(&all);
    }

    /// Rebuild the keys together: after a new bottom storey, the first may need
    /// the second's old key before the second has moved to the third.
    pub(crate) fn follow_prints(&mut self, storeys: &[Storey]) {
        let mut moved = Vec::new();
        for (key, mut print) in std::mem::take(&mut self.printed_plans) {
            if print.is_ground()
                && held(&print.request).is_some()
                && Request::deserialize(&print.request).is_ok()
            {
                let recipe = &mut print.request;
                if let Some((_, title)) = follow(recipe, storeys)
                    && let Some(map) = recipe.as_object_mut()
                {
                    let label = title
                        .strip_prefix("Ground plan ")
                        .or_else(|| title.strip_prefix("Grundriss "));
                    let key = label.map_or(key, |name| format!("ground {name}"));
                    map.insert("name".to_owned(), Value::String(title));
                    moved.push((key, print));
                    continue;
                }
            }
            self.printed_plans.insert(key, print);
        }
        // Two formerly separate storeys can share one label for a while.
        // Keep the preferred language stable even when the spare key sorts first.
        moved.sort_by_key(|(_, print)| print.request.get("german").and_then(Value::as_bool));
        let mut spare = 0;
        for (mut key, print) in moved {
            while self.printed_plans.contains_key(&key) {
                spare += 1;
                key = format!("ground #{spare}");
            }
            self.printed_plans.insert(key, print);
        }
    }

    /// The same binding as on a kept drawing. A renewal during a temporary
    /// merger must not replace the original witnesses with the combined set.
    pub(crate) fn bind_prints(
        &self,
        records: &mut BTreeMap<String, PrintedPlan>,
        gone: &mut BTreeSet<String>,
    ) {
        if !records.values().any(PrintedPlan::is_ground) {
            return;
        }
        let storeys = storeys_now(self);
        let mut previous = BTreeMap::<_, Vec<_>>::new();
        for (key, print) in &self.printed_plans {
            if print.is_ground()
                && !print.needs_storey()
                && let Ok(request) = Request::deserialize(&print.request)
            {
                previous
                    .entry((request.german, request.scope))
                    .or_default()
                    .push(key);
            }
        }
        let mut spare = 0;
        for (mut key, mut print) in std::mem::take(records) {
            if print.is_ground()
                && let Ok(request) = Request::deserialize(&print.request)
            {
                let identity = (request.german, request.scope);
                // Replace all the old records of this storey, including spare
                // keys from a merger. Keep the witnesses of the print being renewed.
                if let Some(keys) = previous.get(&identity) {
                    let old = keys
                        .iter()
                        .copied()
                        .find(|old| **old == key)
                        .or_else(|| keys.first().copied());
                    if let Some(old) = old {
                        key.clone_from(old);
                        gone.extend(keys.iter().copied().filter(|other| **other != key).cloned());
                        if let Some(bound) = self
                            .printed_plans
                            .get(old)
                            .and_then(|p| p.request.get(HELD))
                            && let Some(map) = print.request.as_object_mut()
                        {
                            map.insert(HELD.to_owned(), bound.clone());
                        }
                    }
                } else {
                    // A name can still be in use by the other language or by a
                    // missing level. Do not overwrite that print on a fresh issue.
                    while (self.printed_plans.contains_key(&key) && !gone.contains(&key))
                        || records.contains_key(&key)
                    {
                        spare += 1;
                        key = format!("ground #{spare}");
                    }
                }
                follow(&mut print.request, &storeys);
            }
            records.insert(key, print);
        }
    }

    /// A new plan as it is once it is in the drawing: it remembers the storeys that it shows.
    pub(super) fn with_its_storeys(&self, plan: Drawing) -> Drawing {
        followed(&plan, &storeys_now(self)).unwrap_or(plan)
    }
}

fn held(recipe: &Value) -> Option<Held> {
    Held::deserialize(recipe.get(HELD)?).ok()
}

impl PrintedPlan {
    pub(crate) fn remembers_frame(&self) -> bool {
        holds_frame(&self.request)
    }

    pub(crate) fn is_ground(&self) -> bool {
        self.request.get("ground").is_some_and(|ask| !ask.is_null())
            && self.request.get("permit").is_none_or(Value::is_null)
    }

    pub(crate) fn needs_storey(&self) -> bool {
        self.is_ground()
            && held(&self.request).is_none()
            && Request::deserialize(&self.request).is_ok()
    }

    /// A lost binding is only ambiguous when some candidate remains.
    pub(crate) fn tied(&self, doc: &Doc) -> bool {
        held(&self.request).is_some_and(|old| {
            storeys_now(doc).iter().any(|own| {
                (own.foot - old.foot).abs() <= NEAR
                    || old.walls.iter().any(|id| own.walls.contains_key(id))
            })
        })
    }

    pub(crate) fn superseded_by_set(&self, german: bool) -> bool {
        self.is_ground()
            && Request::deserialize(&self.request).is_ok_and(|request| {
                request.german == german
                    && (request.scope == Scope::NO_LEVEL || held(&self.request).is_none())
            })
    }

    pub(crate) fn remembered_walls(&self) -> BTreeSet<u32> {
        walls_held(&self.request)
    }
}

/// A reader limited to u32 would silently lose the whole storey binding.
pub(super) fn holds_frame(recipe: &Value) -> bool {
    recipe
        .get(HELD)
        .and_then(|own| own.get("walls"))
        .and_then(Value::as_array)
        .is_some_and(|walls| {
            walls
                .iter()
                .any(|id| id.as_u64().is_some_and(|id| id >= TIMBER))
        })
}

/// Only ordinary walls reserve numbers in the ordinary wall counter.
pub(super) fn walls_held(recipe: &Value) -> BTreeSet<u32> {
    held(recipe)
        .into_iter()
        .flat_map(|own| own.walls)
        .filter_map(|id| u32::try_from(id).ok())
        .collect()
}

/// How a plan is called after its storey.
pub(super) fn title_held(recipe: &Value) -> Option<String> {
    held(recipe).map(|own| own.title)
}

/// Whether it remembers its storey: one without a name, and any one of a permit.
pub(super) fn is_level(recipe: &Value) -> bool {
    let by = recipe.get("scope").and_then(|scope| scope.get("by"));
    let by = by.and_then(Value::as_str);
    let is_permit = recipe.get("permit").is_some_and(|own| !own.is_null());
    recipe.get(HELD).is_some() || by == Some("level") || (is_permit && by == Some("storey"))
}

pub(super) fn is_of_level(plan: &Drawing) -> bool {
    is_level(&plan.recipe) || plan.sources.iter().any(|own| is_level(&own.recipe))
}

impl Held {
    /// The storey with the most of its walls, else the one that begins where it did.
    fn find<'a>(&self, all: &'a [Storey], scope: &Scope) -> Option<&'a Storey> {
        let off = |own: &Storey| (own.foot - self.foot).abs();
        let known = |own: &Storey| {
            self.walls
                .iter()
                .filter(|id| own.walls.contains_key(id))
                .count()
        };
        let most = all.iter().map(known).max().unwrap_or_default();
        if most == 0 && matches!(scope, Scope::Storey(_)) {
            return all.iter().find(|own| own.scope == *scope);
        }
        let fits = all.iter().filter(|own| {
            if most > 0 {
                known(own) == most
            } else {
                off(own) <= NEAR
            }
        });
        let best = fits.clone().min_by(|a, b| off(a).total_cmp(&off(b)))?;
        // Never let the order of the storeys break a tie.
        (fits.filter(|own| off(own) == off(best)).count() == 1).then_some(best)
    }
}

/// Brings up to date which storey is meant. Answers how the plan was called after it and how it is called now.
pub(super) fn follow(recipe: &mut Value, all: &[Storey]) -> Option<(String, String)> {
    let old = held(recipe);
    let scope = recipe.get("scope").map(Scope::deserialize)?.ok()?;
    let named_print = recipe.get("name").is_some() && matches!(scope, Scope::Storey(_));
    let own = match &old {
        Some(old) if named_print => all
            .iter()
            .find(|own| own.scope == scope)
            .or_else(|| old.find(all, &scope)),
        Some(old) => old.find(all, &scope),
        None => all.iter().find(|own| own.scope == scope),
    };
    let scope = match own {
        Some(own) => own.scope.clone(),
        // One with a name is found by it when it comes back.
        None if matches!(scope, Scope::Storey(_)) && !all.iter().any(|own| own.scope == scope) => {
            scope
        }
        None => Scope::NO_LEVEL,
    };
    let is_german = recipe.get("german").and_then(Value::as_bool) == Some(true);
    let map = recipe.as_object_mut()?;
    // What was remembered stays, for the day the storey is there again.
    map.insert("scope".to_owned(), serde_json::to_value(scope).ok()?);
    let Some(own) = own else {
        // A deleted frame's number can be issued again. Keep its foot for the
        // usual nearby replacement, but never follow that number to another floor.
        if let Some(mut old) = old
            && old.walls.range(TIMBER..).next().is_some()
        {
            old.walls
                .retain(|id| *id < TIMBER || all.iter().any(|level| level.walls.contains_key(id)));
            map.insert(HELD.to_owned(), serde_json::to_value(old).ok()?);
        }
        return None;
    };
    let title = own.title(is_german);
    // A floor may still be missing between two sets of walls. Do not recruit the
    // other set as witnesses, nor take its foot. Follow a move of our walls, though.
    let known = old
        .iter()
        .flat_map(|old| &old.walls)
        .filter_map(|id| own.walls.get(id));
    let surviving = known.copied().reduce(f64::min);
    let foot = surviving.unwrap_or(own.foot);
    let walls = own.walls.iter().filter_map(|(&id, &at)| {
        let keep = surviving.is_none()
            || old.as_ref().is_some_and(|old| old.walls.contains(&id))
            || (at - foot).abs() <= PLAN;
        keep.then_some(id)
    });
    let next = Held {
        walls: walls.collect(),
        foot,
        title: title.clone(),
    };
    map.insert(HELD.to_owned(), serde_json::to_value(next).ok()?);
    Some((old.map_or_else(|| title.clone(), |old| old.title), title))
}

/// A name that comes from the storey, also with the number of a copy behind it, as it is now.
pub(super) fn renamed(name: &str, (old, new): &(String, String)) -> Option<String> {
    let rest = name.strip_prefix(old.as_str())?;
    let is_copy = |number: &str| number.parse::<u32>().is_ok();
    let is_own = rest.is_empty() || rest.strip_prefix(' ').is_some_and(is_copy);
    (is_own && old != new).then(|| format!("{new}{rest}"))
}

/// The plan with the storeys it shows now. None if nothing about it changes.
pub(super) fn followed(plan: &Drawing, all: &[Storey]) -> Option<Drawing> {
    if !is_of_level(plan) {
        return None;
    }
    let mut next = plan.clone();
    if is_level(&next.recipe) {
        let titles = follow(&mut next.recipe, all);
        // The sheets of a permit get their names otherwise.
        let is_own = next.recipe.get("ground").is_some() && !next.is_permit();
        if let Some(titles) = titles.filter(|_| is_own) {
            let views = next.views.iter_mut().map(|view| &mut view.name);
            for name in std::iter::once(&mut next.name).chain(views) {
                if let Some(new) = renamed(name, &titles) {
                    *name = new;
                }
            }
        }
    }
    for own in &mut next.sources {
        if is_level(&own.recipe) {
            follow(&mut own.recipe, all);
        }
    }
    (next != *plan).then_some(next)
}
