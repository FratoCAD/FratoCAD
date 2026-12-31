//! Plan sets of the sheets of single parts: how their sheets are called, in which order they stand, which part numbers have
//! none, and how such a set is brought in line with the house. That a set is one of parts is seen by its plans.

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use frato_command::{CommandError, Message, Next, Outcome, Text, plural};
use frato_drawing::{Language, Paper};
use frato_timber::{ElementId, Role};
use serde_json::{Value, json};

use super::super::commands::{free_among, summed};
use super::super::kept::Kept;
use super::super::picture::why;
use super::super::stored::{Drawing, Drawings, MOST_DRAWINGS, one_line};
use super::PlanSet;
use super::commands::{named_first, said_apart};
use crate::commands::refused;
use crate::doc::{Doc, PRODUCTION};
use crate::onward::Line;
use crate::params::{Args, bad};
use crate::permit::Shared;
use crate::plan_sheets::Request;
use crate::session::Session;
use crate::sheets::Print;

/// Where a sheet stands by its part number: those without a number last, and of one number by the timber.
type Place = (bool, u32, u64, u64);

/// What most sheets of a set have. Another one was chosen by hand.
#[derive(Clone, Copy)]
struct Usual {
    paper: Paper,
    german: bool,
}

/// Puts new sheets behind the one that comes before them by number. The others stay in the order they have.
fn put_in(old: &mut Vec<(Place, u64)>, mut new: Vec<(Place, u64)>) {
    new.sort_unstable();
    for own in new {
        let all = old.iter().enumerate();
        let before = all.clone().filter(|(_, other)| **other < own);
        let before = before.max_by_key(|(_, other)| **other);
        let at = match before {
            Some((at, _)) => at + 1,
            None => all.min_by_key(|(_, other)| **other).map_or(0, |(at, _)| at),
        };
        old.insert(at, own);
    }
}

impl Drawings {
    /// Whether a set holds sheets of single parts and nothing else.
    pub fn is_of_parts(&self, set: &PlanSet) -> bool {
        let is_part = |id: &u64| self.get(*id).is_some_and(|own| own.part_shown().is_some());
        set.permit.is_none() && !set.plans.is_empty() && set.plans.iter().all(is_part)
    }

    /// The set of parts, if there is just one.
    fn set_of_parts(&self) -> Option<&PlanSet> {
        let mut own = self.sets().iter().filter(|set| self.is_of_parts(set));
        own.next().filter(|_| own.next().is_none())
    }
}

impl Drawing {
    fn is_german(&self) -> bool {
        self.recipe.get("german") == Some(&Value::Bool(true))
    }

    /// Whether somebody did something on the sheet of a part that would be lost with it. That it has a name of its own is
    /// not meant, because one from a version that did not follow the parts looks the same.
    fn has_work(&self, usual: Usual) -> bool {
        self.count_by_hand() > 0
            || !self.own.is_empty()
            || self.scale_by_hand
            || self.number.is_some()
            || self.writing != Kept::default()
            || self.paper() != usual.paper
            || self.is_german() != usual.german
    }
}

impl Doc {
    /// Whether an element is a part that gets a sheet.
    pub(super) fn has_part_sheet(&self, id: u64) -> bool {
        let own = self.model.element(ElementId(id));
        own.is_some_and(|own| self.role(own) != Role::Auxiliary)
    }

    /// The part number of a sheet. A timber that has none yet has that of the equal ones.
    fn number_on(&self, drawing: &Drawing) -> Option<u32> {
        let id = drawing.part_shown().filter(|id| self.has_part_sheet(*id))?;
        let mut all = std::iter::once(id).chain(drawing.equals_known());
        all.find_map(|id| self.number(PRODUCTION, ElementId(id)))
    }

    /// What the sheet of a part is called as long as nobody gives it a name: by the number and the name of the part.
    pub fn name_of_part(&self, id: u64, number: Option<u32>, german: bool) -> String {
        let own = self.model.element(ElementId(id));
        let name = own.map(|own| own.attributes.name.trim());
        let word = if german { "Teil" } else { "Part" };
        let name = name.filter(|name| !name.is_empty()).unwrap_or(word);
        one_line(&match number {
            Some(number) => format!("{number} {name}"),
            None => name.to_owned(),
        })
    }

    /// Lets the sheets of parts be called after their parts as they are now. A name that somebody gave stays, and so does
    /// that of a sheet whose timber is gone.
    pub fn part_sheets_follow_names(&mut self) {
        let mut next: BTreeMap<u64, String> = BTreeMap::new();
        for own in self.drawings.iter() {
            let (Some(old), Some(id)) = (&own.title, own.part_shown()) else {
                continue;
            };
            if self.model.element(ElementId(id)).is_none() {
                continue;
            }
            let name = self.name_of_part(id, self.number_on(own), own.is_german());
            if name != *old {
                next.insert(own.id, name);
            }
        }
        if next.is_empty() {
            return;
        }
        let others = self.drawings.iter();
        let others = others.filter(|own| !next.contains_key(&own.id));
        let mut taken: HashSet<String> = others.map(|own| own.name.clone()).collect();
        for (id, title) in next {
            let Some(own) = self.drawings.get(id) else {
                continue;
            };
            let name = free_among(&title, |name| taken.contains(name));
            taken.insert(name.clone());
            let own = Drawing {
                name,
                title: Some(title),
                ..Drawing::clone(own)
            };
            self.drawings.put(Arc::new(own));
        }
    }

    /// Lets those of these sheets whose names are free again have them, without the number behind.
    fn take_free_names(&mut self, plans: &[u64]) {
        for id in plans {
            let Some(own) = self.drawings.get(*id) else {
                continue;
            };
            let title = own.title.clone().filter(|title| *title != own.name);
            let is_free = |title: &String| self.drawings.iter().all(|own| own.name != *title);
            if let Some(name) = title.filter(is_free) {
                let own = Drawing {
                    name,
                    ..Drawing::clone(own)
                };
                self.drawings.put(Arc::new(own));
            }
        }
    }

    fn placed(&self, plan: u64) -> (Place, u64) {
        let own = self.drawings.get(plan);
        let number = own.and_then(|own| self.number_on(own));
        let part = own.and_then(|own| own.part_shown()).unwrap_or(u64::MAX);
        let place = (number.is_none(), number.unwrap_or_default(), part, plan);
        (place, plan)
    }

    /// These sheets by their part numbers.
    pub(super) fn by_number(&self, plans: &[u64]) -> Vec<u64> {
        let mut all: Vec<(Place, u64)> = plans.iter().map(|id| self.placed(*id)).collect();
        all.sort_unstable();
        all.into_iter().map(|(_, id)| id).collect()
    }

    fn with_new(&self, plans: &[u64], new: &[u64]) -> Vec<u64> {
        let [mut old, new] = [plans, new].map(|all| {
            let all = all.iter().map(|id| self.placed(*id));
            all.collect::<Vec<_>>()
        });
        put_in(&mut old, new);
        old.into_iter().map(|(_, id)| id).collect()
    }

    /// Puts new sheets of parts into the one set of parts, or several of them into a new one with this name.
    pub fn gather_parts(&mut self, new: &[u64], name: String) {
        if let Some(set) = self.drawings.set_of_parts() {
            let plans = self.with_new(&set.plans, new);
            let set = PlanSet {
                plans,
                ..set.clone()
            };
            self.drawings.put_set(set);
        } else if new.len() > 1 {
            self.drawings.add_set(PlanSet {
                id: 0,
                name,
                plans: new.to_vec(),
                permit: None,
                without: Vec::new(),
                rest: BTreeMap::new(),
            });
        }
    }

    /// The part numbers of the house that no sheet in any plan has, and how many there are in all.
    fn numbers_without_sheet(&self) -> (BTreeSet<u32>, usize) {
        let all = self.model.elements();
        let all = all.filter(|(_, own)| self.role(own) != Role::Auxiliary);
        let all = all.filter_map(|(id, _)| self.number(PRODUCTION, id));
        let mut all: BTreeSet<u32> = all.collect();
        let count = all.len();
        for own in self.drawings.iter() {
            if let Some(number) = self.number_on(own) {
                all.remove(&number);
            }
        }
        (all, count)
    }

    /// How many parts have neither a number nor a sheet. Which of them are equal takes their bodies, and nobody waits for
    /// those here.
    fn parts_without_number(&self) -> usize {
        let all = self.model.elements();
        let all = all.filter(|(id, own)| {
            self.role(own) != Role::Auxiliary && self.number(PRODUCTION, *id).is_none()
        });
        let mut all: BTreeSet<u64> = all.map(|(id, _)| id.0).collect();
        if !all.is_empty() {
            for own in self.drawings.iter() {
                for id in own.part_shown().into_iter().chain(own.equals_known()) {
                    all.remove(&id);
                }
            }
        }
        all.len()
    }
}

/// The line that numbers the parts.
fn numbering() -> Line {
    let line = Line::new("list.number", Text::new("Number", "Nummerieren"));
    line.choice("purpose", PRODUCTION, Text::new("production", "produktion"))
}

/// Sheets that stay although they could go.
#[derive(Default)]
struct Stay {
    /// Somebody did something on them.
    worked: Vec<u64>,
    /// Only their name does not follow the part.
    named: Vec<u64>,
    copies: Vec<u64>,
}

impl Stay {
    fn all(&self) -> Vec<u64> {
        [self.worked.as_slice(), &self.named, &self.copies].concat()
    }
}

/// The parts that wait for a number before they get a sheet.
#[derive(Default)]
struct Waiting {
    loose: usize,
    /// These have the number of a different part.
    shared: usize,
}

impl Waiting {
    /// Says how many there are and what comes first.
    fn said(&self) -> Option<Message> {
        let Self { loose, shared } = *self;
        let (mut en, mut de) = (Vec::new(), Vec::new());
        if loose > 0 {
            en.push(format!(
                "{loose} {} without a number",
                plural(loose, "part", "parts")
            ));
            de.push(format!(
                "{loose} {} ohne Nummer",
                plural(loose, "Teil", "Teile")
            ));
        }
        if shared > 0 {
            en.push(format!(
                "{shared} {} with the number of a different one",
                plural(shared, "part", "parts")
            ));
            de.push(format!(
                "{shared} {} mit der Nummer eines anderen",
                plural(shared, "Teil", "Teile")
            ));
        }
        if en.is_empty() {
            return None;
        }
        let line = numbering();
        let (line_en, line_de) = line.quoted();
        let mut said = Message::new(
            format!(
                "Still without a sheet: {}. Number them first ({line_en}), then bring the set in line.",
                en.join(", ")
            ),
            format!(
                "Noch ohne Blatt: {}. Erst nummerieren ({line_de}), dann den Plansatz abgleichen.",
                de.join(", ")
            ),
        );
        said.next = Some(Box::new(line.into()));
        Some(said)
    }
}

/// The sheets of a set as they stand to the house.
#[derive(Default)]
struct Standing {
    /// These go: nothing was done on them, and they show nothing or the same as another one.
    away: Vec<u64>,
    /// Their part is gone.
    left: Stay,
    /// Their parts became equal.
    same: Stay,
    turned: Vec<u64>,
    mixed_with_sheets: usize,
    waiting: Waiting,
    /// So many new ones have no room.
    too_many: usize,
}

impl Session {
    /// What a set of parts does not have. A set of a few chosen parts lacks nothing, so it says so only if it has at least
    /// half of the numbers.
    pub(in super::super) fn parts_missing(&self, set: &PlanSet) -> Option<Message> {
        let doc = self.history.state();
        if !doc.drawings.is_of_parts(set) {
            return None;
        }
        let own = set.plans.iter().filter_map(|id| doc.drawings.get(*id));
        let own: BTreeSet<u32> = own.filter_map(|own| doc.number_on(own)).collect();
        let (missing, all) = doc.numbers_without_sheet();
        if all == 0 || 2 * own.len() < all {
            return None;
        }
        let (count, loose) = (missing.len(), doc.parts_without_number());
        let typed = self.set_typed(set);
        if loose > 0 {
            let line = numbering();
            let (line_en, line_de) = line.quoted();
            let (mut en, mut de) = Default::default();
            if count > 0 {
                en = format!(
                    "{count} part {} no sheet yet. ",
                    plural(count, "number has", "numbers have")
                );
                de = format!(
                    "{count} {} noch kein Blatt. ",
                    plural(count, "Positionsnummer hat", "Positionsnummern haben")
                );
            }
            let mut said = Message::new(
                format!(
                    "{en}{loose} {} no number yet. Number first ({line_en}), then planset set={typed} update=yes adds the sheets.",
                    plural(loose, "part has", "parts have")
                ),
                format!(
                    "{de}{loose} {} noch keine Nummer. Erst nummerieren ({line_de}), dann ergänzt „plansatz plansatz={typed} abgleichen=ja“ die Blätter.",
                    plural(loose, "Teil hat", "Teile haben")
                ),
            );
            said.next = Some(Box::new(line.into()));
            return Some(said);
        }
        if count == 0 {
            return None;
        }
        let mut said = Message::new(
            format!(
                "{count} part {} no sheet yet. planset set={typed} update=yes adds {}.",
                plural(count, "number has", "numbers have"),
                plural(count, "it", "them")
            ),
            format!(
                "{count} {} noch kein Blatt. „plansatz plansatz={typed} abgleichen=ja“ ergänzt {}.",
                plural(count, "Positionsnummer hat", "Positionsnummern haben"),
                plural(count, "es", "sie")
            ),
        );
        let params = json!({"set": set.id.to_string(), "update": true});
        said.next = Some(Box::new(Next {
            id: "drawing.plan_set",
            label: Text::new("Add", "Ergänzen"),
            params: params.as_object().cloned().unwrap_or_default(),
        }));
        Some(said)
    }

    pub(super) fn need_parts(&self, set: &PlanSet, param: &str) -> Result<(), CommandError> {
        if self.history.state().drawings.is_of_parts(set) {
            return Ok(());
        }
        Err(bad(
            param,
            "goes with a set that holds sheets of single parts and nothing else; permitplan set= brings one for a permit up to date",
            "Das gilt für einen Plansatz, in dem nur Einzelteilblätter liegen; einen für den Bauantrag bringt „bauantragplan plansatz=“ auf den neuen Stand",
        ))
    }

    /// The paper and the language that most sheets of a set have. Of two languages with as many it is that of the first.
    fn usual_in(plans: &[Arc<Drawing>]) -> Usual {
        let mut papers: BTreeMap<&str, usize> = BTreeMap::new();
        for own in plans {
            *papers.entry(&own.paper).or_default() += 1;
        }
        let most = papers
            .iter()
            .max_by_key(|(name, count)| (**count, Reverse(**name)));
        let own = most.and_then(|(name, _)| plans.iter().find(|own| own.paper == **name));
        let german = plans.iter().filter(|own| own.is_german()).count();
        Usual {
            paper: own.map_or(Paper::A4, |own| own.paper()),
            german: match (2 * german).cmp(&plans.len()) {
                Ordering::Equal => plans.first().is_some_and(|own| own.is_german()),
                order => order == Ordering::Greater,
            },
        }
    }

    /// Equal orientations need no comparison, even if a different one fits the timber better now.
    fn would_lose_turn(&mut self, all: &[(u64, &Drawing)], print: Print, shared: &Shared) -> bool {
        let Some((_, first)) = all.first() else {
            return false;
        };
        if all.iter().all(|(_, own)| own.upright == first.upright) {
            return false;
        }
        let mut automatic = HashMap::new();
        all.iter().any(|(part, own)| {
            let layout = automatic.entry(*part).or_insert_with(|| {
                let request = Request::part(own.name.clone(), own.is_german(), *part);
                self.first_drawn(request, print, shared)
                    .ok()
                    .map(|(fresh, ..)| (fresh.upright, fresh.scale))
            });
            // Turning a sheet keeps its scale. Shortening a timber can change both automatic
            // choices at once (e.g. landscape 1:10 becomes portrait 1:5).
            layout.is_none_or(|(upright, scale)| upright != own.upright && scale == own.scale)
        })
    }

    /// Brings a set of parts in line with the house in one step: part numbers without a sheet get one, and sheets that show
    /// nothing any more go, unless somebody worked on them.
    pub(super) fn parts_set_now(
        &mut self,
        args: &Args,
        set: &PlanSet,
    ) -> Result<Outcome, CommandError> {
        self.need_parts(set, "update")?;
        let doc = self.history.snapshot();
        let shared = Shared::new(true);
        // Says so if nobody can tell just now which parts there are, before a sheet is taken for an empty one.
        let kinds = self.kinds_of_parts(&shared)?;
        let ids = kinds.iter().enumerate();
        let ids = ids.flat_map(|(at, own)| own.ids.iter().map(move |id| (*id, at)));
        let kind_of: HashMap<u64, usize> = ids.collect();
        let plans = set.plans.iter().filter_map(|id| doc.drawings.get(*id));
        let plans: Vec<Arc<Drawing>> = plans.cloned().collect();
        let usual = Self::usual_in(&plans);
        let language = if usual.german {
            Language::German
        } else {
            Language::English
        };
        let print = Print {
            paper: Some(usual.paper),
            ..Print::of(args, language)
        };
        let mut counts = HashMap::<u64, usize>::new();
        for part in plans.iter().filter_map(|own| own.part_shown()) {
            *counts.entry(part).or_default() += 1;
        }
        let copied = |part: u64| counts.get(&part).is_some_and(|count| *count > 1);
        let mut standing = Standing::default();
        let mut by_kind: BTreeMap<usize, Vec<(u64, &Drawing)>> = BTreeMap::new();
        for own in &plans {
            let part = own.part_shown().unwrap_or_default();
            match kind_of.get(&part) {
                Some(kind) => by_kind.entry(*kind).or_default().push((part, own)),
                None if copied(part) => standing.left.copies.push(own.id),
                None if own.has_work(usual) => standing.left.worked.push(own.id),
                None if own.title.is_none() => standing.left.named.push(own.id),
                None => standing.away.push(own.id),
            }
        }
        for (kind, all) in by_kind {
            // Do not consolidate existing sheets under a number that still needs sorting out.
            if kinds.get(kind).is_some_and(|group| group.is_mixed) {
                continue;
            }
            // Several sheets of the very same timber are copies that somebody made. Only what became equal has one too many.
            let first = all.iter().map(|(part, _)| *part).min();
            if all.iter().all(|(part, _)| Some(*part) == first) {
                if all.len() > 1 {
                    standing
                        .same
                        .copies
                        .extend(all.iter().map(|(_, own)| own.id));
                }
                continue;
            }
            let ids = all.iter().map(|(_, own)| own.id);
            if all.iter().any(|(_, own)| own.has_work(usual)) {
                standing.same.worked.extend(ids);
            } else if all.iter().any(|(_, own)| own.title.is_none()) {
                standing.same.named.extend(ids);
            } else if self.would_lose_turn(&all, print, &shared) {
                standing.turned.extend(ids);
            } else {
                for (part, own) in all {
                    if copied(part) {
                        standing.same.copies.push(own.id);
                    } else if Some(part) != first {
                        standing.away.push(own.id);
                    }
                }
            }
        }
        let shown = doc.drawings.iter().filter_map(|own| own.part_shown());
        let shown: HashSet<usize> = shown.filter_map(|id| kind_of.get(&id).copied()).collect();
        // For a partly covered number count only the parts still without a sheet, as before.
        let uncovered: HashSet<_> = kinds
            .iter()
            .enumerate()
            .filter(|(at, group)| group.is_mixed && !shown.contains(at))
            .filter_map(|(_, group)| group.number)
            .collect();
        let (missing, _) = doc.numbers_without_sheet();
        let mut new: Vec<u64> = Vec::new();
        for (at, own) in kinds.iter().enumerate() {
            match own.number {
                Some(number) if !own.is_mixed && missing.contains(&number) => {
                    new.extend(own.ids.first())
                }
                Some(number) if own.is_mixed && !uncovered.contains(&number) => {
                    standing.mixed_with_sheets += own.ids.len();
                }
                _ if shown.contains(&at) => {}
                Some(_) => standing.waiting.shared += own.ids.len(),
                None => standing.waiting.loose += own.ids.len(),
            }
        }
        let stay = doc.drawings.len().saturating_sub(standing.away.len());
        if !new.is_empty() && stay.saturating_add(new.len()) > MOST_DRAWINGS {
            // Some of them would be a set that looks whole and is not.
            standing.too_many = new.len();
            new.clear();
            if standing.away.is_empty() {
                let said = said_too_many(standing.too_many, stay);
                return Err(refused(said.en, said.de));
            }
        }
        self.need_room(new.len().saturating_sub(standing.away.len()), 0)?;
        let jobs = new.into_iter().map(|id| (id, print, None)).collect();
        let away: BTreeSet<u64> = standing.away.iter().copied().collect();
        let (made, failed) = self.draw_parts(args, jobs, &away);
        if made.is_empty() && standing.away.is_empty() {
            return Ok(self.said_in_line(set, &standing, (&[], &[]), &failed));
        }
        let names = |ids: &[u64]| -> Vec<String> {
            let all = ids.iter().filter_map(|id| doc.drawings.get(*id));
            all.map(|own| own.name.clone()).collect()
        };
        let gone = names(&standing.away);
        let (drawings, seen): (Vec<_>, Vec<_>) = made
            .into_iter()
            .map(|(drawing, ask, seen)| (drawing, (ask, seen)))
            .unzip();
        let label = Message::new("Bring plan set in line", "Plansatz abgleichen");
        let mut added = Vec::new();
        let outcome = self.add_drawings(label, |doc, _| {
            let all = drawings.into_iter().map(|own| doc.drawings.add(own));
            added = all.collect();
            let stay = set.plans.iter().filter(|id| !away.contains(id));
            let stay: Vec<u64> = stay.copied().collect();
            let plans = doc.with_new(&stay, &added);
            doc.drawings.put_set(PlanSet {
                plans,
                ..set.clone()
            });
            away.iter().for_each(|id| doc.drawings.remove(*id));
            doc.take_free_names(&stay);
        })?;
        let said = self.remarks_of(seen);
        let mut own = self.said_in_line(set, &standing, (&added, &gone), &failed);
        own.notes.extend(summed(said));
        own.notes.extend(outcome.notes);
        Ok(Outcome {
            value: own.value,
            notes: own.notes,
            ..outcome
        })
    }

    /// Says what became of a set that was brought in line.
    fn said_in_line(
        &self,
        set: &PlanSet,
        standing: &Standing,
        (added, gone): (&[u64], &[String]),
        failed: &[(String, CommandError)],
    ) -> Outcome {
        let drawings = &self.history.state().drawings;
        let names = |ids: &[u64], language| {
            let all = ids.iter().filter_map(|id| drawings.get(*id));
            let (open, close) = match language {
                Language::English => ('“', '”'),
                Language::German => ('„', '“'),
            };
            let all = all.map(|own| format!("{open}{}{close}", own.name));
            named_first(all.collect(), language)
        };
        let of = |ids: &[u64]| (names(ids, Language::English), names(ids, Language::German));
        let name = &set.name;
        let mut notes = Vec::new();
        let waiting = standing.waiting.said();
        if added.is_empty() && gone.is_empty() {
            // Nothing to do is said only if that is all there is to say.
            notes.extend(
                (waiting.is_none() && standing.mixed_with_sheets == 0).then(|| {
                    Message::new(
                        format!("Plan set “{name}”: nothing to add and nothing to take away."),
                        format!(
                            "Plansatz „{name}“: Es gibt nichts zu ergänzen und nichts wegzunehmen."
                        ),
                    )
                }),
            );
        } else {
            let (new, away) = (added.len(), gone.len());
            let mut said = Message::new(
                format!(
                    "Plan set “{name}”: {new} {} added, {away} taken away.",
                    plural(new, "sheet", "sheets")
                ),
                format!(
                    "Plansatz „{name}“: {new} {} ergänzt, {away} weggenommen.",
                    plural(new, "Blatt", "Blätter")
                ),
            );
            if new > 0 {
                let (en, de) = of(added);
                said.en.push_str(&format!(" Added: {en}."));
                said.de.push_str(&format!(" Ergänzt: {de}."));
            }
            if away > 0 {
                let quoted = |open: char, close: char| {
                    let all = gone.iter().map(|name| format!("{open}{name}{close}"));
                    all.collect::<Vec<_>>()
                };
                let en = named_first(quoted('“', '”'), Language::English);
                let de = named_first(quoted('„', '“'), Language::German);
                said.en.push_str(&format!(" Taken away: {en}."));
                said.de.push_str(&format!(" Weggenommen: {de}."));
            }
            notes.push(said);
        }
        if standing.too_many > 0 {
            notes.push(said_too_many(standing.too_many, drawings.len()));
        }
        notes.extend(waiting);
        let count = standing.mixed_with_sheets;
        if count > 0 {
            let line = numbering();
            let (en, de) = line.quoted();
            let mut note = Message::new(
                format!(
                    "{count} parts already have sheets but share their number with different parts. Number them again first ({en}), then bring the set in line."
                ),
                format!(
                    "{count} Teile haben schon ein Blatt, tragen aber die Nummer eines anderen Teils. Erst neu nummerieren ({de}), dann den Plansatz abgleichen."
                ),
            );
            note.next = Some(Box::new(line.into()));
            notes.push(note);
        }
        let hand = (
            "because of what was done there by hand",
            "wegen der Arbeit von Hand darauf",
        );
        let old = (
            "because of a name of their own or because they come from an older version",
            "weil sie einen eigenen Namen haben oder aus einer älteren Version stammen",
        );
        let copies = (
            "because several sheets were kept for the same part",
            "weil mehrere Blätter für dasselbe Teil angelegt wurden",
        );
        for (ids, (why_en, why_de)) in [
            (&standing.left.worked, hand),
            (&standing.left.named, old),
            (&standing.left.copies, copies),
        ] {
            if ids.is_empty() {
                continue;
            }
            let (en, de) = of(ids);
            notes.push(Message::new(
                format!(
                    "Sheets that stay though the part is gone, {why_en}: {en}. Whoever does not need them any more throws the plan away."
                ),
                format!(
                    "Diese Blätter bleiben, obwohl das Teil weg ist, {why_de}: {de}. Wer sie nicht mehr braucht, verwirft den Plan."
                ),
            ));
        }
        for (ids, (why_en, why_de)) in [
            (&standing.same.worked, hand),
            (
                &standing.turned,
                (
                    "because some sheets are turned to portrait and others to landscape",
                    "weil manche Blätter im Hochformat und andere im Querformat stehen",
                ),
            ),
            (&standing.same.named, old),
            (&standing.same.copies, copies),
        ] {
            if ids.is_empty() {
                continue;
            }
            let (en, de) = of(ids);
            notes.push(Message::new(
                format!("These show equal parts and stay {why_en}: {en}."),
                format!("Diese zeigen gleiche Teile und bleiben, {why_de}: {de}."),
            ));
        }
        notes.extend(undrawn_parts(failed));
        let now = drawings.sets().iter().find(|own| own.id == set.id);
        notes.extend(now.is_none().then(|| said_apart(name)));
        Outcome {
            value: json!({
                "set": set.id,
                "drawings": now.map(|own| own.plans.clone()).unwrap_or_default(),
                "added": added,
                "taken_away": standing.away,
                "left": standing.left.all(),
                "without_number": standing.waiting.loose,
                "number_of_another": standing.waiting.shared + standing.mixed_with_sheets,
                "no_room_for": standing.too_many,
            }),
            notes,
            ..Outcome::default()
        }
    }
}

/// Says that so many new sheets have no room beside the plans that are there, and what somebody can do.
fn said_too_many(new: usize, there: usize) -> Message {
    Message::new(
        format!(
            "{new} part {} no sheet, and there is no room for {}: a drawing keeps {MOST_DRAWINGS} plans at most and has {there}. None was added. Throw away plans that nobody needs, keep the sheets of chosen parts only (drawplan parts=), or print them (partsheet).",
            plural(new, "number has", "numbers have"),
            plural(new, "it", "all of them")
        ),
        format!(
            "{new} {} noch kein Blatt, und dafür ist kein Platz: Eine Zeichnung hält höchstens {MOST_DRAWINGS} Pläne, und sie hat {there}. Ergänzt wurde keines. Verwirf Pläne, die niemand braucht, behalte nur die Blätter gewählter Teile („planzeichnen teile=“), oder drucke sie („einzelteil“).",
            plural(new, "Positionsnummer hat", "Positionsnummern haben")
        ),
    )
}

/// Which parts got no sheet, and why.
pub(in super::super) fn undrawn_parts(failed: &[(String, CommandError)]) -> Vec<Message> {
    let all = failed.iter().map(|(name, error)| {
        let why = why(error);
        let said = Message::new(
            format!("No sheet could be made: {}", why.en),
            format!("Es ließ sich kein Blatt anlegen: {}", why.de),
        );
        (name.clone(), said)
    });
    summed(all.collect())
}
