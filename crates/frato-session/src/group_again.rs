//! What becomes of the rules of a wall when it gets a group of details, its own once more or another one: what the group
//! says goes before, what it says nothing about stays. Both are told. Specification: `docs/specs/details.md`, section 3.

use std::collections::BTreeMap;

use frato_command::{Language, Message, ParamKind, plural};
use frato_wall::{Chosen, Details, GroupMark, JointRules, Opening, ScrewRule, Situation, Wall};
use serde_json::Value;

use crate::boards::short;
use crate::constructions::Constructions;
use crate::detail_groups::{Group, situation_key, situation_name};
use crate::details::{LONGEST, OF_JOINTS, written};
use crate::elements::PieceOf;
use crate::modules::SPECS;
use crate::screw_rules::{self, VALUES};
use crate::screwless::situation_of;
use crate::specs::t;

/// Stands among the changed rules of a wall of which somebody said that it gets no screws in a situation.
const UNSCREWED: &str = "no_screws/";
/// Stands there with a situation whose screws somebody gave to this wall alone. Drawings of 0.7.0 only have the names of
/// the values.
const SCREWED: &str = "screws/";
/// Stands there before what came from an earlier group and nobody changed by hand.
pub(crate) const KEPT: &str = "kept/";

/// Values in words, each in English and in German.
pub(crate) type Told = Vec<(String, String)>;

/// Where a value of a wall or a roof comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    /// Given for this one alone, or nobody knows any more.
    Hand,
    /// From the group that it has.
    Group,
    /// From a group that it had before.
    Earlier,
}

fn has(mark: &GroupMark, name: &str) -> bool {
    mark.changed.iter().any(|own| own == name)
}

pub(crate) fn origin(mark: Option<&GroupMark>, name: &str) -> Origin {
    match mark {
        Some(mark) if has(mark, &format!("{KEPT}{name}")) => Origin::Earlier,
        Some(mark) if !has(mark, name) => Origin::Group,
        _ => Origin::Hand,
    }
}

/// The name under which a group that says nothing about a value leaves it as it is. None if it goes, because it came from
/// this same group.
pub(crate) fn stays_as(origin: Origin, is_same_group: bool, name: &str) -> Option<String> {
    match origin {
        Origin::Hand => Some(name.to_owned()),
        Origin::Group if is_same_group => None,
        Origin::Group | Origin::Earlier => Some(format!("{KEPT}{name}")),
    }
}

pub(crate) fn is_same_group(mark: Option<&GroupMark>, group: &Group) -> bool {
    mark.is_some_and(|mark| mark.id == group.id)
}

fn unscrewed(situation: Situation) -> String {
    format!("{UNSCREWED}{}", situation_key(situation))
}

fn screwed(situation: Situation) -> String {
    format!("{SCREWED}{}", situation_key(situation))
}

/// Whether the values for screws were changed by a version that did not write down for which situation.
fn is_unsaid(mark: &GroupMark) -> bool {
    let kept = format!("{KEPT}{SCREWED}");
    let is_said = |own: &String| {
        [UNSCREWED, SCREWED, &kept]
            .iter()
            .any(|one| own.starts_with(one))
    };
    VALUES.iter().any(|name| has(mark, name)) && !mark.changed.iter().any(is_said)
}

fn origin_of_screws(mark: Option<&GroupMark>, situation: Situation) -> Origin {
    match mark {
        Some(mark) if !is_unsaid(mark) => origin(Some(mark), &screwed(situation)),
        _ => Origin::Hand,
    }
}

/// Whether somebody said of this wall that it gets no screws there.
pub(crate) fn is_unscrewed(wall: &Wall, situation: Situation) -> bool {
    let mark = unscrewed(situation);
    let is_marked = wall.group.as_ref().is_some_and(|own| has(own, &mark));
    !wall.details.screws.contains_key(&situation) && is_marked
}

/// Remembers for which situations of a wall somebody gave screws, took them away, or said that it gets none.
pub(crate) fn note_screws(wall: &mut Wall, before: &Details, taken: &[Situation]) {
    let Some(mark) = &mut wall.group else {
        return;
    };
    if is_unsaid(mark) {
        mark.changed
            .extend(before.screws.keys().map(|own| screwed(*own)));
    }
    for situation in ScrewRule::situations() {
        let (was, is) = (
            before.screws.get(&situation),
            wall.details.screws.get(&situation),
        );
        let (given, none) = (screwed(situation), unscrewed(situation));
        let now = match (was, is) {
            (_, Some(_)) if was != is => &given,
            (Some(_), None) => &none,
            (None, None) if taken.contains(&situation) => &none,
            _ => continue,
        };
        let kept = format!("{KEPT}{given}");
        mark.changed
            .retain(|name| ![&given, &none, &kept].contains(&name));
        mark.changed.push(now.clone());
    }
}

/// Takes one value of other rules over.
fn take_joint(from: &JointRules, into: &mut JointRules, name: &str) {
    match name {
        "longest" => into.longest = from.longest,
        "heaviest" => into.heaviest = from.heaviest,
        "studs" => into.studs = from.studs,
        "gap" => into.gap = from.gap,
        "sheet_lap" => into.sheet_lap = from.sheet_lap,
        "sheet_lap_inside" => into.sheet_lap_inside = from.sheet_lap_inside,
        "plate_lap" => into.plate_lap = from.plate_lap,
        "windows" => into.windows_later = from.windows_later,
        _ => {}
    }
}

/// What a wall had stays where its group only has the values that every group begins with, unless it came from this same
/// group. Returns the names.
fn keep_joint(
    old: &JointRules,
    new: &mut JointRules,
    mark: Option<&GroupMark>,
    is_same: bool,
) -> Vec<String> {
    let usual = JointRules::default();
    let has = |rules: &JointRules, other: &JointRules, name: &str| {
        let mut same = *rules;
        take_joint(other, &mut same, name);
        same == *rules
    };
    let mut kept = Vec::new();
    for name in OF_JOINTS {
        if has(old, new, name) || !has(new, &usual, name) {
            continue;
        }
        if let Some(own) = stays_as(origin(mark, name), is_same, name) {
            take_joint(old, new, name);
            kept.push(own);
        }
    }
    kept
}

/// The same for the detail that was chosen for the joints of one wall.
pub(crate) fn keep_chosen_joint(
    old: Option<&Chosen>,
    new: Option<&mut Chosen>,
    mark: Option<&GroupMark>,
    is_same: bool,
) -> Vec<String> {
    let old = old.and_then(|own| own.details.joint.as_ref());
    let new = new.and_then(|own| own.details.joint.as_mut());
    old.zip(new)
        .map_or_else(Vec::new, |(old, new)| keep_joint(old, new, mark, is_same))
}

/// Puts back what a wall had and its new rules say nothing about, and returns the names under which it is remembered.
/// `is_same` if it is the group that the wall had: then only what was given for the wall alone comes back.
pub(crate) fn keep_unsaid(
    old: &Details,
    new: &mut Details,
    mark: Option<&GroupMark>,
    is_same: bool,
) -> Vec<String> {
    let was = mark.map_or(&[][..], |mark| mark.changed.as_slice());
    let known = |all: &'static [&'static str]| {
        let all = all.iter().filter(|name| was.iter().any(|own| own == *name));
        all.map(|name| (*name).to_owned())
    };
    let mut names: Vec<String> = Vec::new();
    match (&old.joint, &mut new.joint) {
        (Some(old), Some(new)) => names.extend(keep_joint(old, new, mark, is_same)),
        (Some(rules), none) => {
            let mut left = JointRules::default();
            names.extend(keep_joint(rules, &mut left, mark, is_same));
            // 0.7.0 did not write down who divided a wall by nothing but the usual limits.
            if names.is_empty() && *rules == left {
                let from = match origin(mark, LONGEST.name) {
                    Origin::Group if is_same => Origin::Hand,
                    other => other,
                };
                names.extend(stays_as(from, is_same, LONGEST.name));
            }
            if !names.is_empty() {
                *none = Some(left);
                let drawn = old.drawn.get(&Situation::Joint).filter(|_| !is_same);
                if let Some(drawn) = drawn {
                    new.drawn.insert(Situation::Joint, drawn.clone());
                }
            }
        }
        // Somebody put its elements together.
        (None, Some(rules)) if *rules == JointRules::default() => {
            names.extend(known(&OF_JOINTS));
            if !names.is_empty() {
                new.joint = None;
            }
        }
        (None, None) => names.extend(known(&OF_JOINTS)),
        (None, _) => {}
    }
    let mut is_by_hand = false;
    for (situation, rule) in &old.screws {
        if new.screws.contains_key(situation) {
            continue;
        }
        let from = origin_of_screws(mark, *situation);
        if let Some(own) = stays_as(from, is_same, &screwed(*situation)) {
            is_by_hand |= from == Origin::Hand;
            names.push(own);
            new.screws.insert(*situation, *rule);
        }
    }
    if is_by_hand {
        let before = names.len();
        names.extend(known(&VALUES));
        if names.len() == before {
            names.push(screw_rules::SCREW.name.to_owned());
        }
    }
    let is_left = |name: &&String| {
        let mut all = ScrewRule::situations();
        all.any(|one| **name == unscrewed(one) && !new.screws.contains_key(&one))
    };
    names.extend(was.iter().filter(is_left).cloned());
    names
}

/// These values of a command in words, in English and in German.
pub(crate) fn told_values(
    command: &str,
    names: &[&str],
    values: &BTreeMap<String, Value>,
) -> Option<(String, String)> {
    let spec = SPECS.iter().find(|spec| spec.id == command)?;
    let told = names.iter().filter_map(|name| {
        let param = spec.params.iter().find(|param| param.name == *name)?;
        // What stands in brackets explains how to give it.
        let bare = |label: &'static str| label.split(" (").next().unwrap_or(label);
        let label = match *name == screw_rules::SCREW.name {
            true => ("screw", "Schraube"),
            false => (bare(param.label.en), bare(param.label.de)),
        };
        let value = match (values.get(*name), param.kind) {
            (Some(Value::String(key)), ParamKind::Choice(all)) => {
                let own = all.iter().find(|choice| choice.key == key)?.label;
                (format!(" {}", own.en), format!(" {}", own.de))
            }
            (Some(Value::String(text)), _) => (format!(" {text}"), format!(" {text}")),
            (Some(Value::Bool(yes)), _) => {
                let word = if *yes {
                    t("yes", "ja")
                } else {
                    t("no", "nein")
                };
                (format!(" {}", word.en), format!(" {}", word.de))
            }
            (Some(value), _) => {
                let value = value.as_f64()?;
                let own = |language| format!(" {}", short(value, language));
                (own(Language::English), own(Language::German))
            }
            (None, _) => Default::default(),
        };
        Some((
            format!("{}{}", label.0, value.0),
            format!("{}{}", label.1, value.1),
        ))
    });
    let (en, de): (Vec<String>, Vec<String>) = told.unzip();
    (!en.is_empty()).then(|| (en.join(", "), de.join(", ")))
}

fn is_changed(wall: &Wall, name: &str) -> bool {
    origin(wall.group.as_ref(), name) == Origin::Hand
}

fn values(all: serde_json::Map<String, Value>) -> BTreeMap<String, Value> {
    all.into_iter().collect()
}

/// The values of the rules for the joints of a wall.
fn joint_values(joint: JointRules) -> BTreeMap<String, Value> {
    values(written(&Details {
        joint: Some(joint),
        ..Details::default()
    }))
}

/// `Corner: screw 8x110`.
fn told_screw(situation: Situation, rule: &ScrewRule) -> Option<(String, String)> {
    let screw = [screw_rules::SCREW.name];
    let (en, de) = told_values("wall.screws", &screw, &values(screw_rules::written(rule)))?;
    let place = situation_name(situation);
    Some((format!("{}: {en}", place.en), format!("{}: {de}", place.de)))
}

/// How a wall was divided and screwed by hand and no longer is.
pub(crate) fn replaced(before: &Wall, wall: &Wall) -> Told {
    let mut out = Vec::new();
    let joint = |wall: &Wall| wall.joint_rules().map(joint_values);
    match (joint(before), joint(wall)) {
        (Some(was), Some(is)) => {
            let names = OF_JOINTS.into_iter();
            let names = names.filter(|name| was.get(*name) != is.get(*name));
            let names: Vec<&str> = names.filter(|name| is_changed(before, name)).collect();
            out.extend(told_values("wall.divide", &names, &was));
        }
        // It was put together by hand.
        (None, Some(_)) if before.group.is_some() && is_changed(before, "longest") => {
            out.push(("not divided".to_owned(), "nicht geteilt".to_owned()));
        }
        _ => {}
    }
    for situation in ScrewRule::situations() {
        let of = |wall: &Wall| wall.details.screws.get(&situation).copied();
        let (was, is) = (of(before), of(wall));
        let place = situation_name(situation);
        let is_by_hand = origin_of_screws(before.group.as_ref(), situation) == Origin::Hand;
        let told = match (was, is) {
            (Some(was), Some(is)) if is_by_hand => {
                let (was, is) = (screw_rules::written(&was), screw_rules::written(&is));
                let names = VALUES.into_iter();
                let names = names.filter(|name| was.get(*name) != is.get(*name));
                let names: Vec<&str> = names.filter(|name| is_changed(before, name)).collect();
                told_values("wall.screws", &names, &values(was))
            }
            (None, Some(_)) if is_unscrewed(before, situation) => {
                Some(("no screws".to_owned(), "keine Schrauben".to_owned()))
            }
            _ => None,
        };
        out.extend(
            told.map(|(en, de)| (format!("{}: {en}", place.en), format!("{}: {de}", place.de))),
        );
    }
    out
}

/// What a wall had from its group and no longer has, because the group says nothing about it any more.
fn gone(before: &Wall, wall: &Wall, group: &Group) -> Told {
    let mark = before.group.as_ref();
    if !is_same_group(mark, group) {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(was) = before.joint_rules() {
        let usual = joint_values(JointRules::default());
        let (was, is) = (joint_values(was), wall.joint_rules().map(joint_values));
        let names = OF_JOINTS.into_iter().filter(|name| {
            let own = was.get(*name);
            let now = is.as_ref().map_or(usual.get(*name), |is| is.get(*name));
            let is_gone = own != usual.get(*name) && now == usual.get(*name);
            is_gone && origin(mark, name) == Origin::Group
        });
        let names: Vec<&str> = names.collect();
        out.extend(told_values("wall.divide", &names, &was));
    }
    let screws = before.details.screws.iter();
    let screws = screws.filter(|(own, _)| !wall.details.screws.contains_key(own));
    out.extend(screws.filter_map(|(own, rule)| told_screw(*own, rule)));
    out
}

/// Says what went from a wall that has the present state of its group now.
pub(crate) fn say_gone(before: &Wall, wall: &Wall, group: &Group) -> Option<Message> {
    let (id, name) = (wall.id.0, &group.name);
    let (en, de): (Vec<_>, Vec<_>) = gone(before, wall, group).into_iter().unzip();
    (!en.is_empty()).then(|| {
        Message::new(
            format!(
                "Wall {id} follows {name}, which no longer has: {}.",
                en.join(", ")
            ),
            format!(
                "Wand {id} folgt {name}. Dort gibt es nicht mehr: {}.",
                de.join(", ")
            ),
        )
    })
}

/// What a wall and its openings lose that have no group any more.
pub(crate) fn lost<'a>(wall: &'a Wall, openings: impl Iterator<Item = &'a Opening>) -> Told {
    let mut out = Vec::new();
    if let Some(joint) = wall.joint_rules() {
        let usual = joint_values(JointRules::default());
        let is = joint_values(joint);
        let names = OF_JOINTS.into_iter();
        let names =
            names.filter(|name| is.get(*name) != usual.get(*name) || is_changed(wall, name));
        let names: Vec<&str> = names.filter(|_| wall.group.is_some()).collect();
        out.extend(told_values("wall.divide", &names, &is));
    }
    let screws = wall.details.screws.iter();
    out.extend(screws.filter_map(|(own, rule)| told_screw(*own, rule)));
    let chosen = [&wall.start_detail, &wall.end_detail, &wall.joint_detail].into_iter();
    let chosen = chosen.chain(openings.map(|own| &own.detail)).flatten();
    out.extend(chosen.map(|own| {
        (
            format!("detail {}", own.name),
            format!("Detail {}", own.name),
        )
    }));
    out
}

/// One sentence for all walls that lose the same.
pub(crate) fn say_lost(all: Vec<(u32, Told)>) -> Vec<Message> {
    let mut groups: Vec<(Vec<String>, Told)> = Vec::new();
    for (wall, lost) in all.into_iter().filter(|(_, lost)| !lost.is_empty()) {
        match groups.iter_mut().find(|(_, own)| *own == lost) {
            Some((walls, _)) => walls.push(wall.to_string()),
            None => groups.push((vec![wall.to_string()], lost)),
        }
    }
    let said = groups.into_iter().map(|(walls, lost)| {
        let (en, de): (Vec<_>, Vec<_>) = lost.into_iter().unzip();
        let (count, walls) = (walls.len(), walls.join(", "));
        Message::new(
            format!(
                "{} {walls} without a group no longer {}: {}.",
                plural(count, "Wall", "Walls"),
                plural(count, "has", "have"),
                en.join(", ")
            ),
            format!(
                "Ohne Gruppe {} {} {walls} nicht mehr: {}.",
                plural(count, "hat", "haben"),
                plural(count, "Wand", "Wände"),
                de.join(", ")
            ),
        )
    });
    said.collect()
}

/// In how many elements these walls and roofs are.
pub(crate) fn divided(constructions: &Constructions) -> BTreeMap<PieceOf, usize> {
    let mut out = BTreeMap::new();
    let all = constructions.iter().flat_map(|own| &own.elements);
    for element in all.filter(|own| !own.is_whole) {
        *out.entry(element.of).or_default() += 1;
    }
    out
}

/// Names what is in one piece now and was not before. A division that stays is told where the elements are.
pub(crate) fn say_in_one(
    before: &BTreeMap<PieceOf, usize>,
    now: &BTreeMap<PieceOf, usize>,
) -> Option<Message> {
    let own = before.iter().filter(|(of, _)| !now.contains_key(of));
    let names = own.filter_map(|(of, count)| {
        let (en, de) = match of {
            PieceOf::Wall(_) => ("wall", "Wand"),
            PieceOf::Roof(_) => ("roof", "Dach"),
            PieceOf::Floor(_) => return None,
        };
        let number = of.number();
        Some((
            format!("{en} {number} (was in {count})"),
            format!("{de} {number} (vorher {count})"),
        ))
    });
    let (en, de): (Vec<String>, Vec<String>) = names.unzip();
    (!en.is_empty()).then(|| {
        Message::new(
            format!("No longer divided into elements: {}.", en.join(", ")),
            format!("Nicht mehr in Elemente geteilt: {}.", de.join(", ")),
        )
    })
}

/// What a wall has that its group says nothing about, told where the group is another one or has another state.
pub(crate) fn say_kept(before: &Wall, wall: &Wall, group: &Group) -> Option<Message> {
    let is_same = |mark: &GroupMark| (&mark.id, mark.state) == (&group.id, group.state);
    if before.group.as_ref().is_some_and(is_same) {
        return None;
    }
    let (id, name) = (wall.id.0, &group.name);
    let own = group.usual();
    let mut kept: Vec<(String, String)> = Vec::new();
    let mut lines: Vec<(String, String)> = Vec::new();
    let mark = wall.group.as_ref();
    let chosen = wall.joint_detail.as_ref();
    let chosen = chosen.and_then(|own| group.find(&[Situation::Joint], &own.name));
    let of_group = chosen.and_then(|own| own.details.joint).or(own.joint);
    let is_own = wall.joint_rules() != of_group;
    match wall.joint_rules().filter(|_| is_own) {
        Some(joint) => {
            let names = OF_JOINTS.into_iter();
            let names = names.filter(|name| origin(mark, name) != Origin::Group);
            let names: Vec<&str> = names.collect();
            if let Some(told) = told_values("wall.divide", &names, &joint_values(joint)) {
                kept.push(told);
                lines.push((
                    format!("“elements wall={id} remove=yes”"),
                    format!("„elemente wand={id} entfernen=ja“"),
                ));
            }
        }
        None if is_own => {
            kept.push(("not divided".to_owned(), "nicht geteilt".to_owned()));
            lines.push((
                format!("“elements wall={id}”"),
                format!("„elemente wand={id}“"),
            ));
        }
        None => {}
    }
    let screws = wall.details.screws.iter();
    let screws: Vec<_> = screws
        .filter(|(situation, _)| !own.screws.contains_key(situation))
        .collect();
    let told = screws.iter();
    kept.extend(told.filter_map(|(situation, rule)| told_screw(**situation, rule)));
    if own.screws.is_empty() && !screws.is_empty() {
        lines.push((
            format!("“elementscrews wall={id} screw=none”"),
            format!("„elementschrauben wand={id} schraube=ohne“"),
        ));
    } else {
        lines.extend(screws.iter().map(|(situation, _)| {
            let key = situation_key(**situation);
            (
                format!("“elementscrews wall={id} situation={key} screw=none”"),
                format!(
                    "„elementschrauben wand={id} {} schraube=ohne“",
                    situation_of(key)
                ),
            )
        }));
    }
    if kept.is_empty() {
        return None;
    }
    let (kept_en, kept_de): (Vec<_>, Vec<_>) = kept.into_iter().unzip();
    let (lines_en, lines_de): (Vec<_>, Vec<_>) = lines.into_iter().unzip();
    Some(Message::new(
        format!(
            "Wall {id} keeps what {name} says nothing of its own about: {}. To take it away: {}.",
            kept_en.join(", "),
            lines_en.join(", ")
        ),
        format!(
            "Wand {id} behält, wozu {name} nichts Eigenes sagt: {}. Wer es nicht will: {}.",
            kept_de.join(", "),
            lines_de.join(", ")
        ),
    ))
}
