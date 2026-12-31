//! What windows and house doors take from the group of construction details of their wall: the rules by which they are
//! built in. A group keeps them for its details for windows and for doors, and learns them from a wall. Specification:
//! `docs/specs/window.md`, section 5.

use std::collections::BTreeSet;

use frato_command::{CommandError, Message};
use frato_wall::{Opening, Situation, Wall, WallId};
use frato_window::Installation;
use serde::{Deserialize, Serialize};

use crate::constructions::named;
use crate::detail_groups::{DetailGroups, Group, in_opening, same_name};
use crate::recipe::{Plans, Recipe};
use crate::window_fields::rules_in;
use crate::window_follow::opening_in;
use crate::window_plan::WindowPlan;
use crate::windows::{refit, windows_of};

/// The rules that belong to one detail of a group.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct BuiltIn {
    /// Window or door.
    pub situation: Situation,
    /// The name of the detail.
    pub detail: String,
    #[serde(default)]
    pub rules: Installation,
}

/// The name of the detail that an opening has in its group, as the group calls it, the usual one if none was
/// chosen.
fn detail_of<'a>(group: &'a Group, opening: &'a Opening) -> Option<&'a str> {
    let own = opening.detail.as_ref().map(|own| own.name.as_str());
    let called = |name| group.find(&[in_opening(opening)], name);
    let own = own.map(|name| called(name).map_or(name, |detail| detail.name.as_str()));
    own.or_else(|| usual(group, in_opening(opening)))
}

fn usual(group: &Group, situation: Situation) -> Option<&str> {
    let first = group.of(situation).next();
    first.map(|detail| detail.name.as_str())
}

/// The rules that the group of the wall has for this opening, and the name of the group. A detail without rules of its
/// own goes by the usual one.
pub(crate) fn rules_for<'a>(
    groups: &'a DetailGroups,
    wall: &Wall,
    opening: &'a Opening,
) -> Option<(&'a Installation, &'a str)> {
    let group = groups.by_id(&wall.group.as_ref()?.id)?;
    let situation = in_opening(opening);
    let of = |name: &str| {
        let mut all = group.built_in.iter();
        all.find(|own| own.situation == situation && same_name(&own.detail, name))
    };
    let own = detail_of(group, opening).and_then(of);
    let own = own.or_else(|| of(usual(group, situation)?))?;
    Some((&own.rules, &group.name))
}

/// The rules of the usual detail of a situation.
pub(crate) fn usual_rules(group: &Group, situation: Situation) -> Option<Installation> {
    let name = usual(group, situation)?;
    let mut all = group.built_in.iter();
    let own = all.find(|own| own.situation == situation && same_name(&own.detail, name));
    own.map(|own| own.rules.clone())
}

/// Brings the rules in line after the details of a situation have changed. `before` are those of the detail that was
/// the usual one: another one that takes its place, and has none, goes by them as it did until now.
pub(crate) fn settle(group: &mut Group, situation: Situation, before: Option<Installation>) {
    prune(group);
    let detail = usual(group, situation).map(str::to_owned);
    if let (Some(detail), Some(rules)) = (detail, before)
        && usual_rules(group, situation).is_none()
    {
        group.built_in.push(BuiltIn {
            situation,
            detail,
            rules,
        });
    }
}

/// The leaf of a door says it before the panes beside it.
fn first_to_learn_from(window: &&WindowPlan) -> (bool, u32) {
    (!window.is_door(), window.number)
}

/// A detail builds in its windows from now on like the one that stands in this opening, if there is one.
pub(crate) fn learn_from(
    group: &mut Group,
    (situation, detail): (Situation, &str),
    opening: u32,
    plans: &Plans,
) {
    let windows = windows_of(plans).filter(|window| window.opening == Some(opening));
    if let Some(window) = windows.min_by_key(first_to_learn_from) {
        let is_known = |own: &BuiltIn| own.situation == situation && same_name(&own.detail, detail);
        group.built_in.retain(|own| !is_known(own));
        group.built_in.push(BuiltIn {
            situation,
            detail: detail.to_owned(),
            rules: window.rules.clone(),
        });
    }
}

/// The group builds in windows and doors from now on as they are in this wall. Of several with the same detail the
/// first one counts.
pub(crate) fn learn(group: &mut Group, wall: WallId, plans: &Plans) {
    let mut windows: Vec<&WindowPlan> = windows_of(plans).collect();
    windows.sort_by_key(first_to_learn_from);
    let mut seen: Vec<BuiltIn> = Vec::new();
    for window in windows {
        let own = window.opening.and_then(|number| opening_in(plans, number));
        let Some((_, opening)) = own.filter(|(home, _)| home.id == wall) else {
            continue;
        };
        let situation = in_opening(opening);
        let Some(detail) = detail_of(group, opening).map(str::to_owned) else {
            continue;
        };
        let is_known =
            |own: &BuiltIn| own.situation == situation && same_name(&own.detail, &detail);
        if seen.iter().any(is_known) {
            continue;
        }
        group.built_in.retain(|own| !is_known(own));
        let rules = window.rules.clone();
        seen.push(BuiltIn {
            situation,
            detail,
            rules,
        });
    }
    group.built_in.append(&mut seen);
    prune(group);
}

/// Drops the rules of details that the group no longer has.
fn prune(group: &mut Group) {
    let mut all = std::mem::take(&mut group.built_in);
    all.retain(|own| {
        let mut details = group.of(own.situation);
        details.any(|detail| same_name(&detail.name, &own.detail))
    });
    group.built_in = all;
}

/// Lets the windows in these openings be built in as the groups of their walls say, and says so.
pub(crate) fn bring(
    plans: &mut Plans,
    groups: &DetailGroups,
    is_meant: impl Fn(&Opening) -> bool,
) -> Result<Vec<Message>, CommandError> {
    let mut changed: Vec<(WindowPlan, String)> = Vec::new();
    for window in windows_of(plans) {
        let own = window.opening.and_then(|number| opening_in(plans, number));
        let Some((wall, opening)) = own.filter(|(_, opening)| is_meant(opening)) else {
            continue;
        };
        let Some((rules, group)) = rules_for(groups, wall, opening) else {
            continue;
        };
        let rules = rules_in(opening.kind, window.is_door(), rules);
        if rules != window.rules {
            let mut window = window.clone();
            window.rules = rules;
            changed.push((window, group.to_owned()));
        }
    }
    for (window, _) in &mut changed {
        refit(plans, window)?;
        for planned in plans.values_mut() {
            if let Recipe::Window(own) = &mut planned.recipe
                && own.number == window.number
            {
                own.as_mut().clone_from(window);
            }
        }
    }
    let names: BTreeSet<&String> = changed.iter().map(|(_, group)| group).collect();
    let notes = names.into_iter().map(|name| {
        let own = changed.iter().filter(|(_, group)| group == name);
        let titles: Vec<(String, String)> = own
            .map(|(window, _)| {
                let title = |language| window.title(language);
                (
                    title(frato_command::Language::English),
                    title(frato_command::Language::German),
                )
            })
            .collect();
        let (en, de) = named(titles.into_iter());
        Message::new(
            format!("Built in as the group {name} says: {en}."),
            format!("Eingebaut, wie es die Gruppe {name} sagt: {de}."),
        )
    });
    Ok(notes.collect())
}
