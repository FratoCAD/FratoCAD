//! Places where nobody screwed the elements together although others of the same kind in the storey are: a rule that went,
//! or rows that somebody deleted. Specification: `docs/specs/element-screws.md`, section 5.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message, plural};
use frato_timber::{ElementId, JointId};
use frato_wall::{JunctionKind, LayerRole, ScrewRule, Situation, Wall};
use serde_json::json;

use crate::checks::{Finding, Severity};
use crate::constructions::Construction;
use crate::detail_groups::{situation_key, situation_name};
use crate::doc::Doc;
use crate::element_screws::{RowState, base_of};
use crate::elements::PieceOf;
use crate::group_again::is_unscrewed;
use crate::one_level::{ONE_STOREY, storey_height};
use crate::onward;
use crate::recipe::Recipe;
use crate::screw_remarks::{Remark, wall_name};
use crate::screw_rules::written;
use crate::screw_tries::HeldByHand;
use crate::wall_plan::WallPlan;

/// Where elements meet.
struct Place {
    /// As in [`crate::screw_wants::Want`].
    key: String,
    situation: Situation,
    /// The wall whose rule decides, and the other one.
    by: u32,
    other: Option<u32>,
    storey: u32,
    name: Message,
    /// Somebody said that one of the walls gets no screws there.
    is_meant: bool,
}

fn end_word(at_start: bool) -> &'static str {
    if at_start { "start" } else { "end" }
}

fn is_framed(wall: &Wall) -> bool {
    wall.layers.iter().any(|own| own.role == LayerRole::Framing)
}

/// The first wall in each run of neighbouring feet with the same storey name.
/// A floor drawn elsewhere says nothing about which corners belong together.
fn storeys(doc: &Doc) -> BTreeMap<u32, u32> {
    let walls = doc
        .constructions
        .iter()
        .filter_map(|own| match &own.recipe {
            Recipe::Walls(plan) => Some(&plan.set.walls),
            _ => None,
        });
    let mut walls: Vec<_> = walls.flatten().collect();
    walls.sort_unstable_by(|a, b| {
        a.storey
            .cmp(&b.storey)
            .then_with(|| storey_height(a).total_cmp(&storey_height(b)))
    });
    let runs = walls.chunk_by(|a, b| {
        a.storey == b.storey && storey_height(b) - storey_height(a) <= ONE_STOREY + 1e-6
    });
    let mut groups = BTreeMap::new();
    for run in runs {
        if let Some(first) = run.first() {
            groups.extend(run.iter().map(|wall| (wall.id.0, first.id.0)));
        }
    }
    groups
}

/// All corners, tees and joints of elements of one plan, those with screws as well.
fn places(
    doc: &Doc,
    construction: &Construction,
    plan: &WallPlan,
    levels: &BTreeMap<u32, u32>,
) -> Vec<Place> {
    let storey = |wall: &Wall| levels.get(&wall.id.0).copied().unwrap_or(wall.id.0);
    let name = |own: u32, word: (&str, &str), other: &dyn Fn(Language) -> String| {
        let said = |language, word: &str| {
            format!("{}{word}{}", wall_name(doc, own, language), other(language))
        };
        Message::new(
            said(Language::English, word.0),
            said(Language::German, word.1),
        )
    };
    let mut out = Vec::new();
    for junction in frato_wall::junctions(&plan.set).unwrap_or_default() {
        let (runs, butts) = (junction.runs_through.0, junction.butts.0);
        let (Some(host), Some(guest)) = (plan.wall(runs), plan.wall(butts)) else {
            continue;
        };
        if !is_framed(host) || !is_framed(guest) {
            continue;
        }
        let at = end_word(junction.butts_at_start);
        let (key, situation, word) = match (junction.kind, junction.runs_at_start) {
            (JunctionKind::Tee, _) => (
                format!("tee/w{butts}-{at}/w{runs}"),
                Situation::Tee,
                (" at ", " an "),
            ),
            (JunctionKind::Corner, Some(runs_at)) => {
                let mut ends = [(runs, end_word(runs_at)), (butts, at)];
                ends.sort_unstable();
                let [(low, low_end), (high, high_end)] = ends;
                let situation = if junction.room_corner {
                    Situation::Corner
                } else {
                    Situation::InnerCorner
                };
                let key = format!("corner/w{low}-{low_end}/w{high}-{high_end}");
                (key, situation, (" / ", " / "))
            }
            (JunctionKind::Corner, None) => continue,
        };
        out.push(Place {
            key,
            situation,
            by: runs,
            other: Some(butts),
            storey: storey(host),
            name: name(butts, word, &|language| wall_name(doc, runs, language)),
            is_meant: is_unscrewed(host, situation) || is_unscrewed(guest, situation),
        });
    }
    let elements = construction.elements.iter().filter(|own| !own.is_whole);
    for element in elements.filter(|own| own.from > 1.0) {
        let PieceOf::Wall(number) = element.of else {
            continue;
        };
        let Some(wall) = plan.wall(number).filter(|own| is_framed(own)) else {
            continue;
        };
        let at = |_: Language| format!("{:.0}", element.from);
        out.push(Place {
            key: format!("joint/{}", element.key),
            situation: Situation::Joint,
            by: number,
            other: None,
            storey: storey(wall),
            name: name(number, (" at ", " bei "), &at),
            is_meant: is_unscrewed(wall, Situation::Joint),
        });
    }
    out
}

/// The situation as it is typed on a German line.
pub(crate) fn situation_of(key: &str) -> String {
    onward::named("wall.screws", "situation", &json!(key), Language::German)
}

/// The line that gives a wall the rule of the others.
fn line(place: &Place, rule: &ScrewRule, language: Language) -> String {
    let preset = ScrewRule::preset(place.situation).map(|own| written(&own));
    let values = written(rule).into_iter().filter(|(name, value)| {
        let usual = preset.as_ref().and_then(|own| own.get(name));
        name == "screw" || usual != Some(value)
    });
    let values = values
        .map(|(name, value)| format!(" {}", onward::named("wall.screws", &name, &value, language)));
    let values: String = values.collect();
    let key = situation_key(place.situation);
    match language {
        Language::German => format!(
            "„elementschrauben wand={} {}{values}“",
            place.by,
            situation_of(key)
        ),
        Language::English => {
            format!("“elementscrews wall={} situation={key}{values}”", place.by)
        }
    }
}

fn said(
    place: &Place,
    rule: &ScrewRule,
    count: usize,
    is_deleted: bool,
    has_group: bool,
) -> Message {
    let (by, key) = (place.by, situation_key(place.situation));
    let kind = situation_name(place.situation);
    let (why, help) = if is_deleted {
        (
            Message::new("somebody deleted them", "jemand hat sie gelöscht"),
            Message::new(
                format!("“elementscrews wall={by} situation={key} follow=yes” brings them back."),
                format!(
                    "„elementschrauben wand={by} {} folgen=ja“ holt sie zurück.",
                    situation_of(key)
                ),
            ),
        )
    } else {
        let none = match has_group {
            true => (
                " If none are wanted there, “screw=none” says so.",
                " Sollen dort keine hin, sagt das „schraube=ohne“.",
            ),
            false => ("", ""),
        };
        (
            Message::new("no rule wants any", "keine Regel verlangt welche"),
            Message::new(
                format!(
                    "{} sets them as at the others.{}",
                    line(place, rule, Language::English),
                    none.0
                ),
                format!(
                    "{} setzt sie wie an den anderen.{}",
                    line(place, rule, Language::German),
                    none.1
                ),
            ),
        )
    };
    Message::new(
        format!(
            "{} ({}): no screws, {}. {count} other {} of this kind in the storey {} some. {}",
            kind.en,
            place.name.en,
            why.en,
            plural(count, "place", "places"),
            plural(count, "has", "have"),
            help.en
        ),
        format!(
            "{} ({}): keine Schrauben, {}. {count} andere {} dieser Art im Geschoss {} welche. {}",
            kind.de,
            place.name.de,
            why.de,
            plural(count, "Stelle", "Stellen"),
            plural(count, "hat", "haben"),
            help.de
        ),
    )
}

/// One warning for each place without screws where others of its kind in the storey have them by rule. `remarks` tell
/// already why a rule that is there gives none.
pub(crate) fn check(
    doc: &Doc,
    remarks: &[Remark],
    is_in_scope: impl Fn(u64) -> bool,
) -> Vec<Finding> {
    let mut screwed: BTreeSet<&str> = BTreeSet::new();
    let mut deleted: BTreeSet<&str> = BTreeSet::new();
    for (key, row) in doc.element_screws.iter() {
        match row.state {
            RowState::Rule => screwed.insert(base_of(key)),
            RowState::ByHand => false,
            RowState::Deleted => deleted.insert(base_of(key)),
        };
    }
    if screwed.is_empty() {
        return Vec::new();
    }
    let by_hand = doc.element_screws.iter();
    let by_hand = by_hand.filter(|(_, row)| row.state == RowState::ByHand);
    let by_hand: BTreeSet<&str> = by_hand.map(|(key, _)| base_of(key)).collect();
    let known: BTreeSet<&str> = remarks.iter().map(|own| own.key.as_str()).collect();
    let by_rule: BTreeSet<JointId> = doc.element_screws.by_rule();
    let held = HeldByHand::of(doc, &by_rule);
    let levels = storeys(doc);
    let mut all: Vec<(&Construction, &WallPlan, Place)> = Vec::new();
    for construction in doc.constructions.iter() {
        if let Recipe::Walls(plan) = &construction.recipe {
            let own = places(doc, construction, plan, &levels).into_iter();
            all.extend(own.map(|place| (construction, plan, place)));
        }
    }
    let wants = doc.constructions.iter().flat_map(|own| &own.screws);
    let wants: BTreeMap<&str, &ScrewRule> =
        wants.map(|own| (own.key.as_str(), &own.rule)).collect();
    // The rules of the places that have screws, by storey and kind.
    let mut others: BTreeMap<(u32, &str), Vec<&ScrewRule>> = BTreeMap::new();
    for (_, _, place) in &all {
        if let Some(rule) = wants.get(place.key.as_str())
            && screwed.contains(place.key.as_str())
        {
            let kind = (place.storey, situation_key(place.situation));
            others.entry(kind).or_default().push(rule);
        }
    }
    let mut found = Vec::new();
    for (construction, plan, place) in &all {
        let key = place.key.as_str();
        let rules = others.get(&(place.storey, situation_key(place.situation)));
        let Some(rules) = rules else { continue };
        let is_deleted = deleted.contains(key);
        let has_rule = wants.contains_key(key);
        if screwed.contains(key)
            || by_hand.contains(key)
            || known.contains(key)
            || (has_rule && !is_deleted)
            || (place.is_meant && !has_rule)
        {
            continue;
        }
        // What the most of them have.
        let count = |rule: &ScrewRule| rules.iter().filter(|own| **own == rule).count();
        let Some(rule) = rules.iter().rev().max_by_key(|own| count(own)) else {
            continue;
        };
        let walls = [Some(place.by), place.other].into_iter().flatten();
        let walls: Vec<u32> = walls.collect();
        let of = |wall: u32| -> BTreeSet<ElementId> {
            let own = construction.part_keys();
            let own = own.filter(|(key, _)| plan.wall_of(key) == Some(wall));
            own.map(|(_, id)| id).collect()
        };
        let ids: Vec<BTreeSet<ElementId>> = if place.other.is_some() {
            walls.iter().map(|wall| of(*wall)).collect()
        } else {
            beside(construction, key)
        };
        let is_held = match ids.as_slice() {
            [one, other] => held.is_between(|id| one.contains(&id), |id| other.contains(&id)),
            _ => false,
        };
        let ids: BTreeSet<ElementId> = ids.into_iter().flatten().collect();
        if is_held || !ids.iter().any(|id| is_in_scope(id.0)) {
            continue;
        }
        let has_group = plan.wall(place.by).is_some_and(|own| own.group.is_some());
        // Where the rule is still there it wants to be followed again, else there is none to follow.
        let said = said(place, rule, rules.len(), is_deleted && has_rule, has_group);
        let mut finding = Finding::new("element_screws", Severity::Warning, said);
        finding.elements = ids.into_iter().map(|id| id.0).collect();
        found.push(finding);
    }
    found
}

/// The parts of the elements at both sides of a joint.
fn beside(construction: &Construction, key: &str) -> Vec<BTreeSet<ElementId>> {
    let all = &construction.elements;
    let own = all
        .iter()
        .find(|own| key.strip_prefix("joint/") == Some(own.key.as_str()));
    let Some(own) = own else {
        return Vec::new();
    };
    let mut before = all.iter();
    let before = before.find(|other| other.of == own.of && (other.to - own.from).abs() < 1.0);
    let parts = [before, Some(own)].into_iter().flatten();
    let ids = parts.map(|own| own.parts.iter().filter_map(|key| construction.part(key)));
    ids.map(Iterator::collect).collect()
}
