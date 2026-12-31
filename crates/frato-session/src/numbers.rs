//! Numbers by hand and their check: `list.assign`, `list.check`, and the options of `list.number`
//! (`start`, `keep`, `by`). See `docs/specs/checks.md`.
//!
//! Which parts are the same workpiece is decided by `frato_lists::identical_groups`; this file
//! only uses the answer.

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, plural,
};
use frato_geom::{Aabb, DVec3};
use frato_lists::{
    IdentitySettings, Numbering, NumberingSettings, PartInput, Section, Shared, identical_groups,
    number, split_by_hand,
};
use frato_timber::ElementId;
use serde_json::{Value, json};

use crate::commands::{list_error, nothing_selected, refused};
use crate::diffs::{self, points_of};
use crate::doc::{Doc, PRODUCTION};
use crate::lists::PURPOSES;
use crate::modules::Module;
use crate::onward::Line;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};
use crate::views::among;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "list.check" => session.list_check(args),
        "list.assign" => session.list_assign(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| {
        session.need_elements()?;
        if selection && id == "list.assign" && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        Ok(())
    },
};

static ASSIGN_MODES: [Choice; 5] = [
    choice(
        "hold",
        "Give all of them one number",
        "Allen dieselbe Nummer geben",
    ),
    Choice {
        also: &["hochzählen"],
        ..choice(
            "count",
            "Count up, one after the other",
            "Nacheinander hochzählen",
        )
    },
    choice(
        "take",
        "Take the number of another part",
        "Die Nummer eines anderen Teils übernehmen",
    ),
    choice(
        "shift",
        "Shift a range of numbers",
        "Einen Bereich von Nummern verschieben",
    ),
    Choice {
        also: &["wegnehmen"],
        ..choice("clear", "Take the numbers away", "Nummern wegnehmen")
    },
];

/// Most numbers, and most parts of each kind under one number, that a message names.
const MOST_NAMED: usize = 5;
/// The highest number that is given out.
pub(crate) const MOST_NUMBER: u64 = 1_000_000;

/// What can be checked.
static CHECKED: [Choice; 3] = [
    PURPOSES[0],
    PURPOSES[1],
    choice("assembly", "Assemblies", "Baugruppen"),
];

static SPECS: &[CommandSpec] = &[
    spec(
        "list.check",
        t("check", "prüfen"),
        t("Check numbers", "Nummern prüfen"),
        t(
            "Shows for each number which parts no longer fit it, and which equal parts carry different numbers. Names a reference part and says in words how the others differ. With `purpose` `assembly` the same for assemblies. Changes nothing.",
            "Zeigt je Nummer, welche Teile nicht mehr passen, und welche gleichen Teile verschiedene Nummern tragen. Nennt ein Bezugsteil und sagt in Worten, wie die anderen abweichen. Mit `purpose` `assembly` dasselbe für Baugruppen. Ändert nichts.",
        ),
        CommandGroup::List,
        None,
        &[
            ELEMENTS,
            p(
                "purpose",
                "Numbers for",
                "Nummern für",
                ParamKind::Choice(&CHECKED),
                Fallback::Text("production"),
            ),
        ],
    ),
    spec(
        "list.assign",
        t("assign", "position"),
        t("Set numbers by hand", "Nummern von Hand setzen"),
        t(
            "Gives the chosen parts one number, counts up in the order chosen, along a direction or as a line across the model meets them, takes the number of another part, shifts a whole range of numbers, or takes the numbers away.",
            "Gibt den gewählten Teilen eine Nummer, zählt in der gewählten Reihenfolge oder entlang einer Richtung hoch oder so, wie eine Linie durch das Modell sie trifft, übernimmt die Nummer eines anderen Teils, verschiebt einen ganzen Bereich von Nummern oder nimmt die Nummern weg.",
        ),
        CommandGroup::List,
        None,
        &[
            ELEMENTS,
            p(
                "mode",
                "How",
                "Wie",
                ParamKind::Choice(&ASSIGN_MODES),
                Fallback::Text("count"),
            ),
            p(
                "number",
                "Number (when counting and shifting the first one)",
                "Nummer (beim Zählen und Verschieben die erste)",
                ParamKind::Count,
                Fallback::Optional,
            ),
            p(
                "step",
                "Step when counting",
                "Schritt beim Zählen",
                ParamKind::Count,
                Fallback::Number(1.0),
            ),
            p(
                "along",
                "Order along the direction",
                "Reihenfolge entlang der Richtung",
                ParamKind::Direction,
                Fallback::Optional,
            ),
            p(
                "from",
                "Take the number from",
                "Nummer übernehmen von",
                ParamKind::Element,
                Fallback::Optional,
            ),
            p(
                "force",
                "Even if the parts differ",
                "Auch wenn die Teile verschieden sind",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            p(
                "purpose",
                "Number for",
                "Nummer für",
                ParamKind::Choice(&PURPOSES),
                Fallback::Text("production"),
            ),
            p(
                "by",
                "Shift by, down with a minus",
                "Verschieben um, mit Minus nach unten",
                ParamKind::Number,
                Fallback::Optional,
            ),
            p(
                "last",
                "Last number to shift",
                "Letzte Nummer, die verschoben wird",
                ParamKind::Count,
                Fallback::Optional,
            ),
            p(
                "start",
                "Count along a line, from here",
                "Entlang einer Linie zählen, von hier",
                ParamKind::Point,
                Fallback::Optional,
            ),
            p(
                "end",
                "to here",
                "bis hier",
                ParamKind::Point,
                Fallback::Optional,
            ),
            p(
                "seen",
                "Direction in which the line is seen (left out: from above)",
                "Blickrichtung auf die Linie (ohne Angabe von oben)",
                ParamKind::Direction,
                Fallback::Optional,
            ),
        ],
    ),
];

/// How new numbers are given out by `list.number`.
pub(crate) static NUMBER_BY: [Choice; 7] = [
    choice(
        "group",
        "Group, then section and length",
        "Gruppe, dann Querschnitt und Länge",
    ),
    choice("name", "Name", "Name"),
    choice("material", "Material", "Material"),
    choice("section", "Section and length", "Querschnitt und Länge"),
    choice(
        "position",
        "Position in the drawing (X, then Y, then Z)",
        "Lage in der Zeichnung (X, dann Y, dann Z)",
    ),
    choice("id", "Order of drawing", "Reihenfolge des Zeichnens"),
    choice(
        "assembly",
        "Assembly, then as by group",
        "Baugruppe, dann wie nach Gruppe",
    ),
];

/// The settings that decide which parts are equal for the numbers of parts and assemblies: the name counts.
pub(crate) fn identity() -> IdentitySettings {
    IdentitySettings {
        compare_names: true,
        ..IdentitySettings::default()
    }
}

pub(crate) fn label(id: u64, name: &str) -> (String, String) {
    let name = ElementId(id).with_name(name);
    (format!("element {name}"), format!("Holz {name}"))
}

fn none_listed() -> CommandError {
    refused(
        "None of these elements appears in the lists.",
        "Keines dieser Hölzer erscheint in den Listen.",
    )
}

fn join(words: &[String]) -> String {
    words.join(", ")
}

pub(crate) fn text(en: &str, de: &str) -> Value {
    json!({"en": en, "de": de})
}

/// What a check of numbers answers.
pub(crate) fn answer(purpose: &str, checked: usize, groups: Vec<Value>) -> Outcome {
    let faults = groups
        .iter()
        .filter(|group| group.get("hint") != Some(&Value::Bool(true)))
        .count();
    let summary = if faults == 0 {
        Message::new("The numbers are right.", "Die Nummern stimmen.")
    } else {
        Message::new(
            format!(
                "{} {} with the numbers.",
                faults,
                plural(faults, "problem", "problems")
            ),
            format!(
                "{} {} mit den Nummern.",
                faults,
                plural(faults, "Problem", "Probleme")
            ),
        )
    };
    Outcome {
        value: json!({
            "purpose": purpose,
            "checked": checked,
            "ok": faults == 0,
            "groups": groups,
        }),
        notes: vec![summary],
        ..Outcome::default()
    }
}

fn to_number(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl Session {
    /// The place of the outermost assembly of each part in the row of their numbers. Those without one come last.
    fn assembly_ranks(&self) -> (HashMap<u64, usize>, Vec<u64>) {
        let assemblies = &self.history.state().assemblies;
        let (_, parents) = assemblies.owners();
        let outer = assemblies
            .iter()
            .filter(|own| !parents.contains_key(&own.id));
        let mut outer: Vec<_> = outer.collect();
        outer.sort_unstable_by_key(|own| (own.number.is_none(), &own.prefix, own.number, own.id));
        let ids = outer.iter().map(|assembly| assembly.id).collect();
        let ranks = outer.into_iter().enumerate();
        let ranks = ranks.flat_map(|(rank, assembly)| {
            let leaves = assemblies.leaves(assembly.id).into_iter();
            leaves.map(move |element| (element.0, rank))
        });
        (ranks.collect(), ids)
    }

    /// The middle of each part's blank in the world.
    fn part_centres(&self) -> HashMap<ElementId, DVec3> {
        let plan = self
            .with_engine(|engine| {
                engine.wait_for_plan();
                engine.plan().cloned()
            })
            .flatten();
        let Some(plan) = plan else {
            return HashMap::new();
        };
        let doc = self.history.state();
        plan.parts
            .iter()
            .filter_map(|planned| {
                let element = doc.model.element(planned.id)?;
                let around = Aabb::around(points_of(&planned.part.blank))?;
                Some((planned.id, element.frame.point_to_world(around.centre())))
            })
            .collect()
    }

    /// The production numbers as lists, part sheets and BTLx files show them, so that all say the same:
    /// a number that a part has stays, also if the part was changed since, and a part without one has
    /// that of its equals. What then has none gets the next free one, which only the lists show.
    pub(crate) fn numbering_now(&self, inputs: &[PartInput]) -> Result<Numbering, CommandError> {
        self.numbering_of(self.history.state(), inputs)
    }

    /// The same in another state of the drawing.
    pub(crate) fn numbering_of(
        &self,
        doc: &Doc,
        inputs: &[PartInput],
    ) -> Result<Numbering, CommandError> {
        let numbers = doc.numbers.get(PRODUCTION);
        let numbers = numbers.into_iter().flatten();
        let settings = NumberingSettings {
            by_hand: numbers.map(|(id, number)| (id.0, *number)).collect(),
            ..NumberingSettings::default()
        };
        number(inputs, &settings).map_err(list_error)
    }

    /// Whether equal parts have a number that the drawing knows, one of their own or that of their equals.
    pub(crate) fn is_numbered(&self, equal: &[u64]) -> bool {
        let doc = self.history.state();
        let mut equal = equal.iter();
        equal.any(|id| doc.number(PRODUCTION, ElementId(*id)).is_some())
    }

    /// Says which parts carry one number and are not equal (any more), and how they get numbers of their
    /// own. Only of numbers that one of the parts `meant` has.
    pub(crate) fn mixed_numbers(
        &self,
        numbering: &Numbering,
        meant: impl Fn(u64) -> bool,
    ) -> Option<Message> {
        let doc = self.history.state();
        let by_hand = doc.given_numbers(PRODUCTION);
        let mut kinds: BTreeMap<u32, Vec<&[u64]>> = BTreeMap::new();
        for class in &numbering.classes {
            kinds.entry(class.number).or_default().push(&class.elements);
        }
        kinds.retain(|_, kinds| {
            kinds.len() > 1 && kinds.iter().any(|ids| ids.iter().any(|id| meant(*id)))
        });
        if kinds.is_empty() {
            return None;
        }
        let few = |ids: &[u64]| {
            let named = ids.iter().take(MOST_NAMED);
            let mut named: Vec<String> = named.map(|id| doc.model.called(ElementId(*id))).collect();
            if ids.len() > MOST_NAMED {
                named.push("…".to_owned());
            }
            named.join(", ")
        };
        let (mut en, mut de) = (Vec::new(), Vec::new());
        for (number, kinds) in kinds.iter().take(MOST_NAMED) {
            let mut all: Vec<String> = kinds.iter().take(MOST_NAMED).map(|ids| few(ids)).collect();
            if kinds.len() > MOST_NAMED {
                all.push("…".to_owned());
            }
            let all = all.join(" | ");
            en.push(format!(
                "Number {number} stands on parts that are not equal: {all}."
            ));
            de.push(format!(
                "Nummer {number} steht auf Teilen, die nicht gleich sind: {all}."
            ));
        }
        let more = kinds.len().saturating_sub(MOST_NAMED);
        if more > 0 {
            en.push(format!(
                "The same goes for {more} more {}.",
                plural(more, "number", "numbers")
            ));
            de.push(format!(
                "Das gilt auch für {more} weitere {}.",
                plural(more, "Nummer", "Nummern")
            ));
        }
        // Automatic numbering leaves numbers by hand alone. One kind of parts under a number may keep it.
        let mut held: Vec<String> = Vec::new();
        for kinds in kinds.values() {
            let given = kinds.iter().map(|ids| {
                let given = ids.iter().filter(|id| by_hand.contains_key(id));
                given
                    .map(|id| ElementId(*id).to_string())
                    .collect::<Vec<_>>()
            });
            let mut given: Vec<Vec<String>> = given.filter(|ids| !ids.is_empty()).collect();
            given.sort_by_key(|ids| Reverse(ids.len()));
            held.extend(given.into_iter().skip(1).flatten());
        }
        en.push("Each has a row, a sheet and a count of its own.".to_owned());
        de.push(
            "Jede Art hat ihre eigene Zeile, ihr eigenes Blatt und ihre eigene Stückzahl."
                .to_owned(),
        );
        let mut next = None;
        if held.is_empty() {
            let line = Line::new("list.number", t("Number anew", "Neu nummerieren"));
            let line = line.choice("purpose", PRODUCTION, t("production", "produktion"));
            let (line_en, line_de) = line.quoted();
            en.push(format!("To number them anew: {line_en}."));
            de.push(format!("Neu nummerieren: {line_de}."));
            next = Some(Box::new(line.into()));
        } else {
            let held = held.join(",");
            en.push(format!(
                "To number them anew, first take away what was given by hand: `assign {held} mode=clear`, then `number production`."
            ));
            de.push(format!(
                "Neu nummerieren: erst die Nummern von Hand wegnehmen mit „position {held} wie=wegnehmen“, dann „nummern produktion“."
            ));
        }
        let said = Message::new(en.join(" "), de.join(" "));
        Some(Message { next, ..said })
    }

    fn list_check(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let purpose = need(args.choice("purpose"), "purpose")?;
        if purpose == "assembly" {
            return self.check_assemblies(args);
        }
        let scope: BTreeSet<u64> = args
            .elements("elements")
            .unwrap_or_default()
            .iter()
            .map(|id| id.0)
            .collect();
        // The same facts as numbering has, or the check would find fault with fresh numbers.
        let inputs = self.part_inputs(false, purpose)?;
        let classes = identical_groups(&inputs, &identity()).map_err(list_error)?;
        let by_id: HashMap<u64, &PartInput> = inputs.iter().map(|part| (part.id, part)).collect();
        let class_of: HashMap<u64, usize> = classes
            .iter()
            .enumerate()
            .flat_map(|(index, members)| members.iter().map(move |id| (*id, index)))
            .collect();
        let touches = |ids: &[u64]| scope.is_empty() || ids.iter().any(|id| scope.contains(id));
        let checked = inputs.iter().filter(|part| touches(&[part.id])).count();
        if checked == 0 && !scope.is_empty() {
            return Err(none_listed());
        }
        let name_of = |id: u64| by_id.get(&id).map_or("", |part| part.name.as_str());
        let mut groups: Vec<Value> = Vec::new();

        // A number on parts that are not equal.
        let mut by_number: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
        for part in &inputs {
            if let Some(number) = part.part_number {
                by_number.entry(number).or_default().push(part.id);
            }
        }
        // A drawing need not be numbered yet. Once numbering has begun,
        // newly added parts must not pass the check unnoticed.
        if !by_number.is_empty() {
            let missing: Vec<_> = inputs
                .iter()
                .filter(|p| p.part_number.is_none() && touches(&[p.id]))
                .map(|p| p.id)
                .collect();
            if !missing.is_empty() {
                let parts: Vec<_> = missing
                    .iter()
                    .map(|&id| {
                        let (en, de) = label(id, name_of(id));
                        json!({"element": id, "text": text(&en, &de)})
                    })
                    .collect();
                groups.push(json!({
                    "kind": "missing_number",
                    "elements": missing,
                    "parts": parts,
                    "text": text("These parts have no number.", "Diese Teile haben keine Nummer."),
                }));
            }
        }
        for (number, ids) in &by_number {
            let mut members: BTreeMap<usize, Vec<u64>> = BTreeMap::new();
            for id in ids {
                if let Some(class) = class_of.get(id) {
                    members.entry(*class).or_default().push(*id);
                }
            }
            if members.len() < 2 || !touches(ids) {
                continue;
            }
            // The reference is the lowest part of the class with most parts here.
            let Some((reference_class, reference_id)) = members
                .iter()
                .max_by_key(|(_, m)| (m.len(), Reverse(m.first().copied().unwrap_or(u64::MAX))))
                .and_then(|(class, m)| m.first().map(|id| (*class, *id)))
            else {
                continue;
            };
            let Some(reference) = by_id.get(&reference_id) else {
                continue;
            };
            let differing = members
                .iter()
                .filter(|(class, _)| **class != reference_class);
            let mut differing: Vec<u64> = differing.flat_map(|(_, m)| m).copied().collect();
            // Of the parts asked about, unless they are the ones that are right.
            if differing.iter().any(|id| scope.contains(id)) {
                differing.retain(|id| scope.contains(id));
            }
            let parts = differing.iter().filter_map(|id| {
                let other = by_id.get(id)?;
                Some(part_json(*id, name_of(*id), reference, other))
            });
            let parts: Vec<Value> = parts.collect();
            let (en, de) = label(reference_id, name_of(reference_id));
            groups.push(json!({
                "kind": "number_differs",
                "number": number,
                "reference": reference_id,
                "elements": ids,
                "parts": parts,
                "text": text(
                    &format!("Number {number} sits on parts that differ. Reference part: {en}."),
                    &format!("Nummer {number} hängt an Teilen, die sich unterscheiden. Bezugsteil: {de}."),
                ),
            }));
        }

        // Equal parts with different numbers.
        for members in &classes {
            let numbers: BTreeSet<u32> = members
                .iter()
                .filter_map(|id| by_id.get(id).and_then(|part| part.part_number))
                .collect();
            if numbers.len() < 2 || !touches(members) {
                continue;
            }
            let reference_id = members
                .iter()
                .filter_map(|id| Some((by_id.get(id)?.part_number?, *id)))
                .min()
                .map_or(0, |(_, id)| id);
            let list: Vec<String> = numbers.iter().map(u32::to_string).collect();
            let (en, de) = label(reference_id, name_of(reference_id));
            groups.push(json!({
                "kind": "equal_numbers_differ",
                "hint": true,
                "severity": "hint",
                "numbers": numbers,
                "reference": reference_id,
                "elements": members,
                "parts": members
                    .iter()
                    .map(|id| json!({
                        "element": id,
                        "number": by_id.get(id).and_then(|part| part.part_number),
                    }))
                    .collect::<Vec<_>>(),
                "text": text(
                    &format!(
                        "Equal parts carry different numbers ({}). Reference part: {en}.",
                        join(&list)
                    ),
                    &format!(
                        "Gleiche Teile tragen verschiedene Nummern ({}). Bezugsteil: {de}.",
                        join(&list)
                    ),
                ),
            }));
        }

        Ok(answer(purpose, checked, groups))
    }

    fn list_assign(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let purpose = need(args.choice("purpose"), "purpose")?;
        let mode = need(args.choice("mode"), "mode")?;
        let force = args.flag("force") == Some(true);
        let inputs = self.part_inputs(false, purpose)?;
        let by_id: HashMap<u64, &PartInput> = inputs.iter().map(|part| (part.id, part)).collect();
        let mut chosen: Vec<ElementId> = args.elements("elements").unwrap_or_default().to_vec();
        chosen.retain(|id| by_id.contains_key(&id.0));
        if chosen.is_empty() {
            return Err(none_listed());
        }
        if mode == "shift" {
            return self.shift_numbers(args, purpose, &chosen.into_iter().collect());
        }
        let mut notes = Vec::new();
        let mut chosen = self.met_by_line(args, chosen, &mut notes)?;
        if let Some(direction) = args.vector("along") {
            let centres = self.part_centres();
            let key = |id: &ElementId| {
                centres
                    .get(id)
                    .map_or(0.0, |centre| (centre.dot(direction) * 100.0).round())
            };
            chosen.sort_by(|a, b| key(a).total_cmp(&key(b)).then(a.cmp(b)));
        }
        let classes = identical_groups(&inputs, &identity()).map_err(list_error)?;
        let class_of: HashMap<u64, usize> = classes
            .iter()
            .enumerate()
            .flat_map(|(index, members)| members.iter().map(move |id| (*id, index)))
            .collect();
        let existing: BTreeMap<ElementId, u32> = self
            .history
            .state()
            .numbers
            .get(purpose)
            .cloned()
            .unwrap_or_default();
        let called = |id: ElementId| self.history.state().model.called(id);
        let chosen_set: BTreeSet<ElementId> = chosen.iter().copied().collect();
        // The numbers that parts outside the choice carry.
        let mut elsewhere: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
        for (id, number) in &existing {
            if !chosen_set.contains(id) && by_id.contains_key(&id.0) {
                elsewhere.entry(*number).or_default().push(id.0);
            }
        }
        let numbers: Vec<Option<u32>> = match mode {
            "clear" => vec![None; chosen.len()],
            "hold" | "take" => {
                let own_classes: BTreeSet<Option<usize>> = chosen
                    .iter()
                    .map(|id| class_of.get(&id.0).copied())
                    .collect();
                let number = if mode == "take" {
                    let from = need(args.element("from"), "from")?;
                    let number = existing.get(&from).copied().ok_or_else(|| {
                        refused(
                            format!("Element {} has no number.", called(from)),
                            format!("Das Holz {} hat keine Nummer.", called(from)),
                        )
                    })?;
                    let from_class = class_of.get(&from.0).copied();
                    if !force && own_classes.iter().any(|class| *class != from_class) {
                        let other = chosen
                            .iter()
                            .find(|id| class_of.get(&id.0).copied() != from_class)
                            .map_or_else(String::new, |id| called(*id));
                        return Err(refused(
                            format!(
                                "Element {other} is not equal to element {}, so it cannot take its number. Use force to do it anyway.",
                                called(from)
                            ),
                            format!(
                                "Das Holz {other} ist nicht gleich dem Holz {}, es kann dessen Nummer nicht übernehmen. Mit force geht es trotzdem.",
                                called(from)
                            ),
                        ));
                    }
                    number
                } else {
                    match args.count("number") {
                        Some(number) => to_number(number as u64),
                        None => chosen
                            .iter()
                            .find_map(|id| existing.get(id).copied())
                            .unwrap_or_else(|| lowest_free(&elsewhere, 1)),
                    }
                };
                if mode == "hold" && !force && own_classes.len() > 1 {
                    let first = chosen.first().map_or_else(String::new, |id| called(*id));
                    let first_class = chosen.first().and_then(|id| class_of.get(&id.0)).copied();
                    let other = chosen
                        .iter()
                        .find(|id| class_of.get(&id.0).copied() != first_class)
                        .map_or_else(String::new, |id| called(*id));
                    return Err(refused(
                        format!(
                            "Elements {first} and {other} are not equal parts, so they cannot share a number. Use force to do it anyway."
                        ),
                        format!(
                            "Die Hölzer {first} und {other} sind nicht gleich, sie können keine Nummer teilen. Mit force geht es trotzdem."
                        ),
                    ));
                }
                // A number that sits on parts that differ from these.
                let wanted: BTreeSet<Option<usize>> = own_classes;
                let clash = elsewhere.get(&number).and_then(|holders| {
                    holders
                        .iter()
                        .find(|id| !wanted.contains(&class_of.get(id).copied()))
                });
                if let (Some(holder), false) = (clash, force) {
                    let holder = called(ElementId(*holder));
                    return Err(refused(
                        format!(
                            "Number {number} belongs to element {holder}, which is a different part. Use force to do it anyway."
                        ),
                        format!(
                            "Die Nummer {number} gehört dem Holz {holder}, das ein anderes Teil ist. Mit force geht es trotzdem."
                        ),
                    ));
                }
                vec![Some(number); chosen.len()]
            }
            _ => {
                let start = match args.count("number") {
                    Some(number) => number as u64,
                    None => u64::from(elsewhere.keys().next_back().map_or(0, |n| *n)) + 1,
                };
                let step = args.count("step").unwrap_or(1) as u64;
                let mut numbers = Vec::with_capacity(chosen.len());
                for index in 0..chosen.len() {
                    let value = start.saturating_add((index as u64).saturating_mul(step));
                    if value > MOST_NUMBER {
                        return Err(refused(
                            format!("The numbers would go above {MOST_NUMBER}."),
                            format!("Die Nummern würden über {MOST_NUMBER} steigen."),
                        ));
                    }
                    let number = to_number(value);
                    if let Some(holder) = elsewhere.get(&number).and_then(|h| h.first()) {
                        let holder = called(ElementId(*holder));
                        notes.push(Message::new(
                            format!("Number {number} is also on element {holder}."),
                            format!("Die Nummer {number} liegt auch auf dem Holz {holder}."),
                        ));
                    }
                    numbers.push(Some(number));
                }
                numbers
            }
        };
        let assignments: Vec<(ElementId, Option<u32>)> =
            chosen.iter().copied().zip(numbers).collect();
        let key = purpose.to_owned();
        let mut outcome = self.edit(
            Message::new("Set numbers", "Nummern setzen"),
            None,
            move |doc, _| {
                let map = doc.numbers.entry(key.clone()).or_default();
                let by_hand = doc.by_hand.entry(key).or_default();
                for (id, number) in assignments {
                    match number {
                        Some(number) => {
                            map.insert(id, number);
                            by_hand.insert(id);
                        }
                        None => {
                            map.remove(&id);
                            by_hand.remove(&id);
                        }
                    }
                }
                Ok(())
            },
        )?;
        outcome.notes.extend(notes);
        Ok(outcome)
    }

    pub(crate) fn list_number(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let purpose = need(args.choice("purpose"), "purpose")?;
        let plain = ![
            "start", "keep", "by", "block", "parts", "storey", "view", "single", "gapless",
        ]
        .iter()
        .any(|name| args.given(name));
        let start = to_number(need(args.count("start"), "start")? as u64);
        let keep = args.flag("keep") != Some(false);
        let mut by = args.choice("by").unwrap_or("group");
        let block = args.count("block").map(|block| to_number(block as u64));
        let block = block.filter(|block| *block > 0);
        if block.is_some() && !args.given("by") {
            by = "assembly";
        }
        if block.is_some() && by != "assembly" {
            return Err(bad(
                "block",
                "room for each assembly is only for numbers by assembly, by=assembly",
                "Platz für jede Baugruppe gibt es nur nach Baugruppen, nach=assembly",
            ));
        }
        let is_gapless = args.flag("gapless") == Some(true);
        if is_gapless && block.is_some() {
            return Err(bad(
                "gapless",
                "with room for each assembly the numbers cannot be in one row",
                "mit Platz für jede Baugruppe können die Nummern nicht am Stück sein",
            ));
        }
        let meant = self.parts_meant(among(args), args.text("storey"), args.text("view"))?;
        let is_meant = |id: u64| {
            let meant = meant.as_ref();
            meant.is_none_or(|meant| meant.contains(&ElementId(id)))
        };
        let (ranks, ranked_assemblies) = if by == "assembly" {
            self.assembly_ranks()
        } else {
            (HashMap::new(), Vec::new())
        };
        let centres = if by == "position" {
            self.part_centres()
        } else {
            HashMap::new()
        };
        let inputs = self.part_inputs(false, purpose)?;
        // What is not meant stays as it is, just like a number by hand.
        let mut fixed = self.history.state().given_numbers(purpose);
        let meant_by_hand = |part: &&PartInput| is_meant(part.id) && fixed.contains_key(&part.id);
        let by_hand = inputs.iter().filter(meant_by_hand).count();
        let numbers = self.history.state().numbers.get(purpose);
        let numbers = numbers.into_iter().flatten();
        fixed.extend(
            numbers
                .map(|(id, number)| (id.0, *number))
                .filter(|(id, _)| !is_meant(*id)),
        );
        let has_part = |part: &PartInput| is_meant(part.id) || fixed.contains_key(&part.id);
        let inputs: Vec<PartInput> = inputs.into_iter().filter(has_part).collect();
        if !plain && !inputs.iter().any(|part| is_meant(part.id)) {
            return Err(refused(
                "None of the parts that are meant appears in the lists.",
                "Keines der gemeinten Teile erscheint in den Listen.",
            ));
        }
        let by_id: HashMap<u64, &PartInput> = inputs.iter().map(|part| (part.id, part)).collect();
        let mut equal = match args.flag("single") {
            Some(true) => inputs.iter().map(|part| vec![part.id]).collect(),
            _ => identical_groups(&inputs, &identity()).map_err(list_error)?,
        };
        let old = |id: &u64| by_id.get(id).and_then(|part| part.part_number);
        let mut owner: BTreeSet<u32> = fixed.values().copied().collect();
        let mut held = fixed.clone();
        if keep {
            // Where one number now sits on different workpieces the largest class
            // keeps it, then the lowest id. A number by hand always has priority.
            equal.sort_by_key(|ids| (Reverse(ids.len()), ids.first().copied()));
            for ids in &equal {
                let mut own: BTreeSet<_> =
                    ids.iter().filter_map(|id| fixed.get(id).copied()).collect();
                for id in ids {
                    if let Some(n) = old(id)
                        && (own.contains(&n) || owner.insert(n))
                    {
                        own.insert(n);
                        held.insert(*id, n);
                    }
                }
            }
        }
        // Keep separate marks even on equal parts. The unnumbered ones follow
        // the most frequent valid mark, the lowest on a tie.
        let shared = equal.iter().flat_map(|ids| {
            let outside: BTreeSet<u32> = (ids.iter().filter(|id| !is_meant(**id)))
                .filter_map(|id| fixed.get(id).copied())
                .collect();
            split_by_hand(ids, &held).into_iter().map(move |own| {
                let follows = own.like.is_some_and(|like| outside.contains(&like));
                (own, follows)
            })
        });
        let (shared, follows): (Vec<Shared>, Vec<bool>) = shared.unzip();
        let classes: Vec<&[u64]> = shared
            .iter()
            .map(|class| class.members.as_slice())
            .collect();
        let mut chosen: Vec<_> = shared
            .iter()
            .map(|class| class.given.or(class.like))
            .collect();
        // The rest, in the order asked for, from `start` on, into the gaps.
        let reference = |slot: usize| {
            classes
                .get(slot)
                .and_then(|class| class.first())
                .and_then(|id| by_id.get(id))
                .copied()
        };
        let mut fresh: Vec<usize> = (0..classes.len())
            .filter(|&slot| chosen.get(slot).copied().flatten().is_none())
            .collect();
        // Equal parts of several assemblies belong to the first of them.
        let first = classes.iter().map(|members| {
            let ranks = members.iter().filter_map(|id| ranks.get(id).copied());
            ranks.min().unwrap_or(usize::MAX)
        });
        let first: Vec<usize> = first.collect();
        let rank = |slot: usize| first.get(slot).copied().unwrap_or(usize::MAX);
        fresh.sort_by(|&a, &b| {
            let own = rank(a).cmp(&rank(b));
            own.then_with(|| order(by, reference(a), reference(b), &centres))
        });
        let mut next = start;
        let mut in_row = None;
        if is_gapless && !fresh.is_empty() {
            let count = to_number(fresh.len() as u64);
            next = free_row(&owner, start, count).ok_or_else(ran_out)?;
            in_row = Some((next, next.saturating_add(count - 1)));
        }
        for batch in fresh.chunk_by(|a, b| rank(*a) == rank(*b)) {
            let own = batch.first().map_or(usize::MAX, |slot| rank(*slot));
            if let Some(block) = block {
                // Where the assembly has numbers already, else the first room that is empty.
                let slots = (0..classes.len()).filter(|slot| rank(*slot) == own);
                let kept = slots.filter_map(|slot| chosen.get(slot).copied().flatten());
                let kept = kept.filter(|number| *number >= start).min();
                next = match kept {
                    Some(kept) => kept - (kept - start) % block,
                    None => empty_room(&owner, start, block).ok_or_else(ran_out)?,
                };
                let last = next.checked_add(block - 1).ok_or_else(ran_out)?;
                let needed = owner.range(next..=last).count() + batch.len();
                let assemblies = &self.history.state().assemblies;
                let assembly = ranked_assemblies.get(own);
                // The parts in none come last: nobody follows whose room they could take.
                if let Some(assembly) = assembly.and_then(|id| assemblies.get(*id))
                    && needed > block as usize
                {
                    let name = match assembly.name.trim() {
                        "" => format!("#{}", assembly.id),
                        name => name.to_owned(),
                    };
                    return Err(refused(
                        format!(
                            "Assembly {name}: the number block needs room for {needed} numbers; it has {block}."
                        ),
                        format!(
                            "Baugruppe {name}: Der Nummernblock braucht Platz für {needed} Nummern; er hat {block}."
                        ),
                    ));
                }
            }
            for slot in batch {
                while owner.contains(&next) {
                    next = next.checked_add(1).ok_or_else(ran_out)?;
                }
                owner.insert(next);
                if let Some(entry) = chosen.get_mut(*slot) {
                    *entry = Some(next);
                }
            }
        }
        // Also those of parts that are in no list at the moment.
        let fixed = fixed.into_iter();
        let mut numbers: BTreeMap<ElementId, u32> =
            fixed.map(|(id, number)| (ElementId(id), number)).collect();
        let mut renumbered = 0usize;
        let mut kept_outside = 0usize;
        let mut like_outside = 0usize;
        for ((members, number), follows) in classes.iter().zip(&chosen).zip(follows) {
            let Some(number) = number else { continue };
            for id in *members {
                numbers.insert(ElementId(*id), *number);
                let before = by_id.get(id).and_then(|part| part.part_number);
                let is_new = before != Some(*number);
                renumbered += usize::from(is_new && before.is_some());
                kept_outside += usize::from(follows && !keep && !is_new);
                like_outside += usize::from(follows && is_new && *number < start);
            }
        }
        let mut separate = BTreeSet::new();
        let mut joined = 0;
        for ids in &equal {
            if !ids.iter().any(|id| is_meant(*id)) {
                continue;
            }
            let before: BTreeSet<_> = ids.iter().filter_map(old).collect();
            if before.len() < 2 {
                continue;
            }
            let after: BTreeSet<_> = ids
                .iter()
                .filter_map(|id| numbers.get(&ElementId(*id)).copied())
                .collect();
            if keep && after.len() > 1 {
                separate.extend(before.intersection(&after).copied());
            } else if !keep {
                joined += before.len().saturating_sub(after.len());
            }
        }
        let conflicts = inputs
            .iter()
            .filter_map(|part| {
                let n = part.part_number?;
                (numbers.get(&ElementId(part.id)) != Some(&n)).then_some(n)
            })
            .collect::<BTreeSet<_>>()
            .len();
        let mut outcome = self.edit(
            Message::new("Number parts", "Teile nummerieren"),
            None,
            move |doc, _| {
                doc.take_numbers(purpose, numbers);
                Ok(())
            },
        )?;
        outcome.notes.extend(told_by_hand(by_hand));
        if kept_outside > 0 {
            outcome.notes.push(Message::new(
                format!(
                    "{kept_outside} {} the old number, because equal parts that are not meant have it. With `single=yes` each part that is meant gets one of its own.",
                    plural(kept_outside, "part keeps", "parts keep")
                ),
                format!(
                    "{kept_outside} {} die alte Nummer, weil gleiche Teile, die nicht gemeint sind, sie tragen. Mit „einzeln=ja“ bekommt jedes gemeinte Teil eine eigene.",
                    plural(kept_outside, "Teil behält", "Teile behalten")
                ),
            ));
        }
        if like_outside > 0 {
            outcome.notes.push(Message::new(
                format!(
                    "{like_outside} {} no number from {start} on, but that of equal parts that are not meant. With `single=yes` each part that is meant gets one of its own.",
                    plural(like_outside, "part gets", "parts get")
                ),
                format!(
                    "{like_outside} {} keine Nummer ab {start}, sondern die von gleichen Teilen, die nicht gemeint sind. Mit „einzeln=ja“ bekommt jedes gemeinte Teil eine eigene.",
                    plural(like_outside, "Teil bekommt", "Teile bekommen")
                ),
            ));
        }
        outcome.notes.extend(in_row.map(|(first, last)| {
            Message::new(
                format!("New numbers: {first} to {last}."),
                format!("Neue Nummern: {first} bis {last}."),
            )
        }));
        if separate.len() > 1 {
            let count = separate.len();
            let few = separate
                .iter()
                .take(MOST_NAMED)
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            outcome.notes.push(Message::new(
                format!("{count} numbers stay separate on equal parts ({few}). `keep=no` joins them except for numbers given by hand."),
                format!("{count} Nummern bleiben bei gleichen Teilen getrennt ({few}). „behalten=nein“ fasst sie zusammen, ausgenommen die Nummern von Hand."),
            ));
        }
        if joined > 0 {
            outcome.notes.push(Message::new(
                format!(
                    "Equal parts joined: {joined} fewer {}.",
                    plural(joined, "number", "numbers")
                ),
                format!(
                    "Gleiche Teile zusammengefasst: {joined} {} weniger.",
                    plural(joined, "Nummer", "Nummern")
                ),
            ));
        }
        if plain && conflicts > 0 {
            outcome.notes.push(Message::new(
                format!(
                    "{conflicts} {} fixed because {} on different parts.",
                    plural(conflicts, "number was", "numbers were"),
                    plural(conflicts, "it sat", "they sat")
                ),
                format!(
                    "{conflicts} {} korrigiert, weil {} an verschiedenen Teilen {}.",
                    plural(conflicts, "Nummer wurde", "Nummern wurden"),
                    plural(conflicts, "sie", "sie"),
                    plural(conflicts, "hing", "hingen")
                ),
            ));
        } else if renumbered > 0 {
            outcome.notes.push(Message::new(
                format!(
                    "{renumbered} {} got a new number.",
                    plural(renumbered, "part", "parts")
                ),
                format!(
                    "{renumbered} {} eine neue Nummer bekommen.",
                    plural(renumbered, "Teil hat", "Teile haben")
                ),
            ));
        }
        outcome.changed.sort();
        outcome.changed.dedup();
        Ok(outcome)
    }
}

fn told_by_hand(count: usize) -> Option<Message> {
    (count > 0).then(|| {
        Message::new(
            format!(
                "{count} {} the number given by hand.",
                plural(count, "part keeps", "parts keep")
            ),
            format!(
                "{count} {} die Nummer von Hand.",
                plural(count, "Teil behält", "Teile behalten")
            ),
        )
    })
}

fn ran_out() -> CommandError {
    refused("The numbers ran out.", "Die Nummern sind aufgebraucht.")
}

/// The first of the rooms of `block` numbers from `start` on in which nobody has a number.
fn empty_room(taken: &BTreeSet<u32>, start: u32, block: u32) -> Option<u32> {
    let mut first = start;
    loop {
        let last = first.checked_add(block - 1)?;
        let Some(highest) = taken.range(first..=last).next_back() else {
            return Some(first);
        };
        first = highest
            .checked_sub((highest - start) % block)?
            .checked_add(block)?;
    }
}

/// The first of the numbers from `start` on that begins a row of `count` free ones.
fn free_row(taken: &BTreeSet<u32>, start: u32, count: u32) -> Option<u32> {
    let mut first = start;
    for number in taken.range(start..) {
        if number - first >= count {
            break;
        }
        first = number.checked_add(1)?;
    }
    first.checked_add(count.checked_sub(1)?)?;
    Some(first)
}

/// The lowest number from `from` on that no other part carries.
fn lowest_free(elsewhere: &BTreeMap<u32, Vec<u64>>, from: u32) -> u32 {
    let mut number = from;
    while elsewhere.contains_key(&number) && number < u32::MAX {
        number += 1;
    }
    number
}

fn section_key(part: &PartInput) -> (u8, f64, f64) {
    match part.section {
        Section::Rect { width, height } => (0, width, height),
        Section::Round { diameter } => (1, diameter, 0.0),
        Section::Panel { thickness, width } => (2, thickness, width),
    }
}

fn by_section(a: &PartInput, b: &PartInput) -> Ordering {
    let (ka, kb) = (section_key(a), section_key(b));
    ka.0.cmp(&kb.0)
        .then(ka.1.total_cmp(&kb.1))
        .then(ka.2.total_cmp(&kb.2))
        .then(a.length.total_cmp(&b.length))
}

/// The order in which new numbers are given, for `list.number`'s `by`.
fn order(
    by: &str,
    a: Option<&PartInput>,
    b: Option<&PartInput>,
    centres: &HashMap<ElementId, DVec3>,
) -> Ordering {
    let (Some(a), Some(b)) = (a, b) else {
        return Ordering::Equal;
    };
    let place = |part: &PartInput| {
        centres
            .get(&ElementId(part.id))
            .map_or((0.0, 0.0, 0.0), |c| {
                let tenth = |v: f64| (v * 10.0).round();
                (tenth(c.x), tenth(c.y), tenth(c.z))
            })
    };
    let first = match by {
        "name" => a.name.cmp(&b.name).then_with(|| by_section(a, b)),
        "material" => a.material.cmp(&b.material).then_with(|| by_section(a, b)),
        "section" => by_section(a, b),
        "position" => {
            let (pa, pb) = (place(a), place(b));
            pa.0.total_cmp(&pb.0)
                .then(pa.1.total_cmp(&pb.1))
                .then(pa.2.total_cmp(&pb.2))
        }
        "id" => Ordering::Equal,
        _ => a.group.cmp(&b.group).then_with(|| by_section(a, b)),
    };
    first.then(a.id.cmp(&b.id))
}

/// One part that differs from the reference, with the difference in words.
fn part_json(id: u64, name: &str, reference: &PartInput, other: &PartInput) -> Value {
    let mut described = diffs::describe(reference, other);
    if described.items.is_empty() {
        described.items.push(diffs::hard_to_say());
    }
    let (en, de) = label(id, name);
    let en_words: Vec<String> = described.items.iter().map(|i| i.text.en.clone()).collect();
    let de_words: Vec<String> = described.items.iter().map(|i| i.text.de.clone()).collect();
    json!({
        "element": id,
        "mirrored": described.mirrored,
        "differences": described
            .items
            .iter()
            .map(|i| json!({"kind": i.kind, "text": text(&i.text.en, &i.text.de)}))
            .collect::<Vec<_>>(),
        "text": text(
            &format!("{en}: {}", en_words.join("; ")),
            &format!("{de}: {}", de_words.join("; ")),
        ),
    })
}
