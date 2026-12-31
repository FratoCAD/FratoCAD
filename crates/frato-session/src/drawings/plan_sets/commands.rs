//! `drawing.plan_set`: puts plans together, orders them, and takes a set apart.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::{CommandError, Message, Outcome, plural};
use frato_drawing::Language;
use serde_json::json;

use super::super::stored::{Drawing, one_line};
use super::PlanSet;
use crate::commands::refused;
use crate::params::{Args, bad};
use crate::session::Session;

/// Most plans that a message names. It would cover the model with those of a long set.
const MOST_NAMED: usize = 10;

/// The first of these names, and how many more there are.
pub(in super::super) fn named_first(names: Vec<String>, language: Language) -> String {
    let more = names.len().saturating_sub(MOST_NAMED);
    let mut list = names;
    list.truncate(MOST_NAMED);
    let list = list.join(", ");
    match (more, language) {
        (0, _) => list,
        (_, Language::English) => format!("{list} and {more} more"),
        (_, Language::German) => format!("{list} und {more} weitere"),
    }
}

/// The plan that somebody moved to come from one order to the other. Of two neighbours that changed places nobody can
/// tell, so it is both.
fn moved_in(old: &[u64], new: &[u64]) -> Vec<u64> {
    let mut pairs = old.iter().zip(new);
    let Some((from, to)) = pairs.find(|(a, b)| a != b) else {
        return Vec::new();
    };
    let without = |all: &[u64], id: u64| -> Vec<u64> {
        let others = all.iter().filter(|own| **own != id);
        others.copied().collect()
    };
    let moved = [*to, *from].into_iter();
    let moved = moved.filter(|id| without(old, *id) == without(new, *id));
    moved.collect()
}

fn no_plan_named() -> CommandError {
    bad(
        "drawings",
        "say which plans belong to the set, by their numbers in the list of plans",
        "Welche Pläne gehören dazu: ihre Nummern aus der Planliste angeben",
    )
}

impl Session {
    /// Whether the name of a set tells which one is meant. Two can have the same one in a file that was changed elsewhere.
    fn is_told_by_name(&self, set: &PlanSet) -> bool {
        let sets = self.history.state().drawings.sets().iter();
        sets.filter(|own| own.is_called(&set.name)).count() <= 1
    }

    /// The sets by their names, for a message.
    fn named_sets(&self) -> String {
        let sets = self.history.state().drawings.sets().iter();
        let sets = sets.map(|own| match self.is_told_by_name(own) {
            true => own.name.clone(),
            false => format!("{} {}", own.id, own.name),
        });
        sets.collect::<Vec<_>>().join(", ")
    }

    /// A set in a message: its name in quotes, and before it the number only where that is needed.
    pub(in super::super) fn set_said(&self, set: &PlanSet) -> (String, String) {
        let number = match self.is_told_by_name(set) {
            true => String::new(),
            false => format!("{} ", set.id),
        };
        let name = &set.name;
        (format!("{number}“{name}”"), format!("{number}„{name}“"))
    }

    /// What somebody types behind `set=` for this set.
    pub(in super::super) fn set_typed(&self, set: &PlanSet) -> String {
        let name = &set.name;
        // A number is read as that of a set, and a quote would end the name.
        let is_plain = name.trim().parse::<u64>().is_err() && !name.contains('"');
        if !is_plain || !self.is_told_by_name(set) {
            set.id.to_string()
        } else if name.chars().all(char::is_alphanumeric) {
            name.clone()
        } else {
            format!("\"{name}\"")
        }
    }

    /// A set by its number or its name.
    pub(in super::super) fn set_called(&self, wanted: &str) -> Result<PlanSet, CommandError> {
        let sets = self.history.state().drawings.sets();
        let wanted = wanted.trim();
        let number = wanted.parse::<u64>().ok();
        let by_number = sets.iter().find(|own| Some(own.id) == number);
        let mut named = sets.iter().filter(|own| own.is_called(wanted));
        // Of two with one name nobody knows which is meant.
        let by_name = || named.next().filter(|_| named.next().is_none());
        if let Some(own) = by_number.or_else(by_name) {
            return Ok(own.clone());
        }
        if sets.is_empty() {
            return Err(refused(
                "There is no plan set in this drawing yet. planset drawings=… puts plans together, permitplan makes those for a permit.",
                "In dieser Zeichnung gibt es noch keinen Plansatz. „plansatz pläne=…“ stellt Pläne zusammen, „bauantragplan“ legt die für den Bauantrag an.",
            ));
        }
        let list = self.named_sets();
        Err(bad(
            "set",
            format!("say which plan set is meant: {list}"),
            format!("Welcher Plansatz ist gemeint: {list}"),
        ))
    }

    /// A name that no other set has than this one: with a number behind it if there is one.
    pub(in super::super) fn free_set_name(&self, wanted: &str, of: Option<u64>) -> String {
        let sets = self.history.state().drawings.sets().iter();
        let others: Vec<&PlanSet> = sets.filter(|own| Some(own.id) != of).collect();
        super::super::commands::free_among(wanted, |name| {
            others.iter().any(|own| own.is_called(name))
        })
    }

    /// The plans with these numbers, each once.
    fn plans_in(&self, args: &Args, param: &str) -> Result<Option<Vec<u64>>, CommandError> {
        let Some(keys) = args.keys(param) else {
            return Ok(None);
        };
        let mut known = BTreeSet::new();
        let mut all = Vec::new();
        for key in keys {
            let id = key.trim().parse().map_err(|_| {
                bad(
                    param,
                    format!("“{key}” is no number of a plan; planlist shows them"),
                    format!("„{key}“ ist keine Plannummer; „planliste“ zeigt sie"),
                )
            })?;
            let own = self.drawing_numbered(id, param)?.id;
            if known.insert(own) {
                all.push(own);
            }
        }
        Ok(Some(all))
    }

    fn plan(&self, id: u64) -> Option<&Arc<Drawing>> {
        self.history.state().drawings.get(id)
    }

    /// The names of plans in quotes.
    fn plan_names(&self, plans: &[u64]) -> (String, String) {
        let list = |open: char, close: char, language| {
            let names = plans.iter().filter_map(|id| self.plan(*id));
            let names = names.map(|own| format!("{open}{}{close}", own.name));
            named_first(names.collect(), language)
        };
        let english = list('“', '”', Language::English);
        (english, list('„', '“', Language::German))
    }

    /// What a set comes to now, sheet by sheet.
    fn said_set(&self, id: u64) -> Option<Message> {
        let set = (self.history.state().drawings.sets().iter()).find(|own| own.id == id)?;
        let plans = set.plans.iter().filter_map(|id| self.plan(*id));
        let sheets = plans.map(|own| {
            let number = self.sheet_number(own);
            if self.is_asleep(own.id) || number.is_empty() {
                format!("{} –", own.name)
            } else {
                format!("{} {number}", own.name)
            }
        });
        let sheets: Vec<String> = sheets.collect();
        let (en, de) = self.set_said(set);
        let in_english = named_first(sheets.clone(), Language::English);
        let in_german = named_first(sheets, Language::German);
        Some(Message::new(
            format!("Plan set {en}: {in_english}."),
            format!("Plansatz {de}: {in_german}."),
        ))
    }

    /// Which sheet of a set has which place now, if another order moved only that one.
    fn said_order(&self, id: u64, old: &[u64]) -> Option<Message> {
        let set = (self.history.state().drawings.sets().iter()).find(|own| own.id == id)?;
        let moved = moved_in(old, &set.plans);
        let places = moved.iter().map(|id| {
            let [place, of] = self.place_in_set(*id)?;
            let name = &self.plan(*id)?.name;
            Some((
                format!("“{name}” is sheet {place} of {of} now"),
                format!("„{name}“ ist jetzt Blatt {place} von {of}"),
            ))
        });
        let places: Vec<(String, String)> = places.collect::<Option<_>>()?;
        let (en, de): (Vec<_>, Vec<_>) = places.into_iter().unzip();
        (!en.is_empty())
            .then(|| Message::new(format!("{}.", en.join(", ")), format!("{}.", de.join(", "))))
    }

    pub(in super::super) fn drawing_plan_set(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let Some(wanted) = args.text("set").filter(|own| !own.trim().is_empty()) else {
            return self.new_set(args);
        };
        let old = self.set_called(wanted)?;
        if args.flag("delete") == Some(true) {
            return self.take_apart(&old, args.flag("plans") == Some(true));
        }
        if args.flag("plans") == Some(true) {
            return Err(bad(
                "plans",
                "goes together with delete=yes",
                "Das gilt nur zusammen mit „auflösen=ja“",
            ));
        }
        if args.flag("update") == Some(true) {
            let others = ["name", "add", "take", "drawings", "by_number"];
            if let Some(other) = others.into_iter().find(|own| args.given(own)) {
                return Err(bad(
                    other,
                    "does not go together with update=yes; do one after the other",
                    "Das geht nicht zusammen mit „abgleichen=ja“, sondern danach",
                ));
            }
            return self.parts_set_now(args, &old);
        }
        let name = args.text("name").map(one_line);
        let name = name.filter(|own| !own.is_empty() && *own != old.name);
        let add = self.plans_in(args, "add")?.unwrap_or_default();
        let take = self.plans_in(args, "take")?.unwrap_or_default();
        let order = self.plans_in(args, "drawings")?;
        if let Some(own) = take.iter().find(|own| !old.plans.contains(own)) {
            let (en, de) = self.plan_names(&[*own]);
            return Err(bad(
                "take",
                format!("{en} is not in this set"),
                format!("{de} ist nicht in diesem Plansatz"),
            ));
        }
        let mut next = old.clone();
        for id in &take {
            if let Some(own) = self.plan(*id) {
                next.let_go(own);
            }
        }
        let new = add.iter().filter(|own| !next.plans.contains(own));
        let new: Vec<u64> = new.copied().collect();
        for id in &new {
            if let Some(own) = self.plan(*id) {
                next.take_in(own);
            }
        }
        if let Some(order) = order {
            let own: BTreeSet<u64> = next.plans.iter().copied().collect();
            if own != order.iter().copied().collect() {
                let (en, de) = self.plan_names(&next.plans);
                return Err(bad(
                    "drawings",
                    format!(
                        "the order has to name just the plans of the set: {en}. add and take change which these are"
                    ),
                    format!(
                        "Die Reihenfolge muss genau die Pläne des Plansatzes nennen: {de}. „add“ und „take“ ändern, welche das sind"
                    ),
                ));
            }
            next.plans = order;
        }
        if args.flag("by_number") == Some(true) {
            if args.given("drawings") {
                return Err(bad(
                    "by_number",
                    "does not go together with drawings, which is an order as well",
                    "Das geht nicht zusammen mit „drawings“: Auch das ist eine Reihenfolge",
                ));
            }
            self.need_parts(&next, "by_number")?;
            next.plans = self.history.state().by_number(&next.plans);
        }
        if let Some(name) = name {
            next.name = self.free_set_name(&name, Some(old.id));
        }
        if next == old {
            let is_said = ["name", "add", "take", "drawings", "by_number"];
            if !is_said.into_iter().any(|own| args.given(own)) {
                return Err(bad(
                    "set",
                    "say what becomes of the set: name, add, take, drawings (their order), by_number, update or delete",
                    "Was soll mit dem Plansatz werden: name, add, take, drawings (die Reihenfolge), by_number, update oder delete",
                ));
            }
            return Ok(Outcome {
                value: json!({ "set": old.id, "drawings": old.plans }),
                notes: vec![Message::new(
                    "The plan set is like that already.",
                    "Der Plansatz ist schon so.",
                )],
                ..Outcome::default()
            });
        }
        let moved = self.said_moved(&new, Some(old.id));
        let is_only_order = next.name == old.name && add.is_empty() && take.is_empty();
        let label = Message::new("Change plan set", "Plansatz ändern");
        let (id, is_empty) = (old.id, next.plans.is_empty());
        let mut outcome = self.edit(label, None, |doc, outcome| {
            outcome.value = json!({ "set": next.id, "drawings": next.plans });
            doc.drawings.put_set(next);
            Ok(())
        })?;
        outcome.notes.extend(moved);
        if is_empty {
            outcome.notes.push(said_apart(&old.name));
        }
        let order = is_only_order.then(|| self.said_order(id, &old.plans));
        let said = order.flatten().or_else(|| self.said_set(id));
        outcome.notes.extend(said);
        Ok(outcome)
    }

    /// Says which of these plans leave another set.
    fn said_moved(&self, plans: &[u64], to: Option<u64>) -> Vec<Message> {
        let drawings = &self.history.state().drawings;
        let mut from: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for id in plans {
            if let Some(set) = drawings.set_of(*id).filter(|set| Some(set.id) != to) {
                from.entry(set.id).or_default().push(*id);
            }
        }
        let said = from.into_iter().filter_map(|(id, plans)| {
            let set = drawings.sets().iter().find(|own| own.id == id)?;
            let (en, de) = self.plan_names(&plans);
            let name = &set.name;
            Some(Message::new(
                format!("No longer in the plan set “{name}”: {en}."),
                format!("Nicht mehr im Plansatz „{name}“: {de}."),
            ))
        });
        said.collect()
    }

    fn new_set(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let plans = self.plans_in(args, "drawings")?;
        let add = self.plans_in(args, "add")?.unwrap_or_default();
        let mut plans = plans.unwrap_or_default();
        plans.extend(
            add.into_iter()
                .filter(|own| !plans.contains(own))
                .collect::<Vec<_>>(),
        );
        let of_old = [
            ("take", args.given("take")),
            ("delete", args.flag("delete") == Some(true)),
            ("by_number", args.flag("by_number") == Some(true)),
            ("update", args.flag("update") == Some(true)),
        ];
        if let Some((param, _)) = of_old.into_iter().find(|(_, is_said)| *is_said) {
            return Err(bad(
                param,
                "goes together with set=, the plan set that it changes",
                "Das gilt nur zusammen mit „plansatz=“, dem Plansatz, der sich ändert",
            ));
        }
        if plans.is_empty() {
            return Err(no_plan_named());
        }
        self.need_room(0, 1)?;
        let (_, german) = self.plan_language(args);
        let usual = if german { "Plansatz" } else { "Plan set" };
        let name = args.text("name").map(one_line);
        let name = name.filter(|own| !own.is_empty());
        let set = PlanSet {
            id: 0,
            name: self.free_set_name(name.as_deref().unwrap_or(usual), None),
            plans,
            permit: None,
            without: Vec::new(),
            rest: BTreeMap::new(),
        };
        let moved = self.said_moved(&set.plans, None);
        let label = Message::new("New plan set", "Neuer Plansatz");
        let mut number = 0;
        let mut outcome = self.add_drawings(label, |doc, outcome| {
            let plans = set.plans.clone();
            number = doc.drawings.add_set(set);
            outcome.value = json!({ "set": number, "drawings": plans });
        })?;
        outcome.notes.extend(self.said_set(number));
        outcome.notes.extend(moved);
        Ok(outcome)
    }

    /// Takes a set apart. Its plans stay in the list of plans, unless they are to go as well.
    fn take_apart(&mut self, set: &PlanSet, with_plans: bool) -> Result<Outcome, CommandError> {
        let label = if with_plans {
            Message::new(
                "Delete plan set with its plans",
                "Plansatz mit Plänen löschen",
            )
        } else {
            Message::new("Take plan set apart", "Plansatz auflösen")
        };
        let (en, de) = self.plan_names(&set.plans);
        let plans = set.plans.iter().filter_map(|id| self.plan(*id));
        let by_hand = plans.filter(|own| own.count_by_hand() > 0 || !own.own.is_empty());
        let by_hand = by_hand.count();
        self.edit(label, None, |doc, outcome| {
            doc.drawings.remove_set(set.id);
            if with_plans {
                for id in &set.plans {
                    doc.drawings.remove(*id);
                }
            }
            outcome.value = json!({ "set": set.id });
            outcome.notes.push(said_apart(&set.name));
            outcome.notes.push(if with_plans {
                Message::new(
                    format!("Its plans are no longer in the drawing: {en}."),
                    format!("Seine Pläne sind nicht mehr in der Zeichnung: {de}."),
                )
            } else {
                Message::new(
                    format!("Its plans stay in the list of plans: {en}."),
                    format!("Seine Pläne bleiben in der Planliste: {de}."),
                )
            });
            if with_plans && by_hand > 0 {
                outcome.notes.push(Message::new(
                    format!("{by_hand} of them had changes by hand. Undo brings all of it back."),
                    format!(
                        "{by_hand} davon {} Änderungen von Hand. Rückgängig holt alles zurück.",
                        plural(by_hand, "hatte", "hatten")
                    ),
                ));
            }
            Ok(())
        })
    }
}

pub(super) fn said_apart(name: &str) -> Message {
    Message::new(
        format!("There is no plan set “{name}” any more."),
        format!("Den Plansatz „{name}“ gibt es nicht mehr."),
    )
}
