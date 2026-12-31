//! The plans of a building permit as sheets that stay in the drawing: `drawing.permit` makes a set of them or brings one up
//! to date, and `drawing.keep` takes over a permit that was printed. Which plans there are, how they share the sheets and
//! at which scale comes from the code that prints them.

use std::collections::BTreeMap;
use std::sync::Arc;

use frato_command::{CommandError, Message, Outcome, plural};
use frato_drawing::{Paper, SeenPlan, SheetView};
use serde_json::{Value, json};

use super::super::anchor::Origins;
use super::super::commands::from_newer;
use super::super::picture::why;
use super::super::seen::Seen;
use super::super::stored::{Drawing, one_line, source_of};
use super::super::views::SHOWS_PARTS;
use super::now::adds_missing;
use super::{PlanSet, is_same};
use crate::commands::refused;
use crate::params::Args;
use crate::permit::{Asked, NO_PAGE, Shared, Wanted};
use crate::plan_sheets::{For, PrintedPlan, Request, none_drawn, said_undrawn};
use crate::session::Session;
use crate::sheets::{Print, orientation_key, orientation_named, paper_named};

/// A print that was no longer right when the plan was kept is right for no state of the drawing.
const OUT_OF_DATE: &str = "out of date";

/// A sheet that is not in the drawing yet.
struct NewSheet {
    drawing: Drawing,
    /// What is seen of its plans, what there is to say about each, and which joint made which hole.
    plans: Vec<(SeenPlan, Vec<Message>, Origins)>,
    /// The keys under which prints of its plans are kept.
    keys: Vec<String>,
    /// The place of its first plan among those that were asked for.
    first: usize,
}

/// New sheets, what there is to say about all of them, and which plans could not be drawn, with the reason.
type Made = (Vec<NewSheet>, Vec<Message>, Vec<(String, Message)>);

/// A sheet and what there is to say about it.
type Said = (String, Vec<Message>);

/// Remarks on several sheets. What is said about more than one of them is said once.
fn once(all: &[Said]) -> Vec<Message> {
    let mut notes: Vec<Message> = Vec::new();
    for (name, own) in all {
        for note in own {
            let on = all.iter().filter(|(_, other)| other.contains(note));
            let note = if all.len() == 1 || on.count() > 1 {
                note.clone()
            } else {
                Message {
                    en: format!("“{name}”: {}", note.en),
                    de: format!("„{name}“: {}", note.de),
                    ..note.clone()
                }
            };
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
    }
    notes
}

fn said_sheets(count: usize) -> (String, String) {
    (
        format!("{count} {}", plural(count, "sheet", "sheets")),
        format!("{count} {}", plural(count, "Blatt", "Blättern")),
    )
}

/// How the walls of a detail go with those of its set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Goes {
    /// They were not asked for otherwise, so it stays as it is.
    Stays,
    With,
    /// It shows what the walls are made of on closed plans too: it is that large, or somebody chose its layers.
    KeepsParts,
}

fn set_stage(recipe: &mut serde_json::Map<String, Value>, asked: &Asked) {
    for key in ["permit", "ground"] {
        if let Some(own) = recipe.get_mut(key).and_then(Value::as_object_mut) {
            if asked.stage.is_change() {
                own.remove("stage");
            } else {
                own.insert("stage".to_owned(), json!(asked.stage));
            }
        }
    }
}

/// Writes into the recipe of a plan of a permit what may change for all of them. What only a newer version knows stays.
/// `detail` is there for a detail.
fn write(recipe: &mut Value, asked: &Asked, detail: Option<Goes>) {
    let is_permit = recipe.get("permit").is_some_and(Value::is_object);
    let Some(recipe) = recipe.as_object_mut().filter(|_| is_permit) else {
        return;
    };
    let says = |own: Option<&Value>| own.is_some_and(|own| own.get("closed") == Some(&json!(true)));
    let ground = recipe.get("ground").filter(|own| own.is_object());
    // A detail that was closed says so while the set is built, so that it comes back as it was.
    let was_closed = ground.is_some_and(|own| own.get("closed").is_some());
    // An open one whose permit speaks of closed walls had its layers chosen, see `PermitAsk::keep_built`.
    let is_chosen = !was_closed && says(recipe.get("permit"));
    let stays = ground.is_some()
        && match detail {
            None => false,
            Some(Goes::Stays) => true,
            Some(Goes::KeepsParts) => !was_closed,
            Some(Goes::With) => is_chosen,
        };
    let say = |own: &mut serde_json::Map<String, Value>, name: &str, value: bool| {
        if value {
            own.insert(name.to_owned(), Value::Bool(true));
        } else {
            own.remove(name);
        }
    };
    set_stage(recipe, asked);
    if let Some(own) = recipe.get_mut("permit").and_then(Value::as_object_mut) {
        own.insert("text".to_owned(), json!(asked.text));
        match asked.ground {
            Some(ground) => own.insert("ground".to_owned(), json!(ground)),
            None => own.remove("ground"),
        };
        if !stays {
            say(own, "closed", asked.closed);
        }
        say(own, "metres", asked.metres);
        let ground = own.get_mut("show").and_then(|own| own.get_mut("ground"));
        if let Some(ground) = ground.and_then(Value::as_object_mut) {
            // Once there, the marks of the sections stay: they may have been moved.
            if asked.shows("sections") {
                ground.insert("sections".to_owned(), Value::Bool(true));
            }
        }
    }
    if let Some(own) = recipe.get_mut("ground").and_then(Value::as_object_mut) {
        if detail.is_some() && was_closed && !stays && !asked.closed {
            own.insert("closed".to_owned(), Value::Bool(false));
        } else if !stays {
            say(own, "closed", asked.closed);
        }
        say(own, "metres", asked.metres);
    }
}

/// Lets the views stay where they are though their pictures begin somewhere else now, for example because the ground is
/// lower: ±0.00 keeps its place on the paper.
fn stand_still(next: &mut Drawing, old: &[SheetView], new: &[SheetView]) {
    let of_plan = next.scale;
    for view in &mut next.views {
        let find = |all: &[SheetView]| all.iter().find(|own| own.key == view.id).map(|own| own.low);
        if let (Some(old), Some(new)) = (find(old), find(new)) {
            let by = (new - old) / view.scale.unwrap_or(of_plan);
            let [right, up] = &mut view.at;
            *right += by.x;
            *up += by.y;
        }
    }
}

impl Session {
    /// Draws these plans on sheets that are to be kept.
    fn permit_sheets(
        &self,
        asked: &Asked,
        wanted: &[(usize, Wanted)],
        (print, used): (Print, For),
    ) -> Result<Made, CommandError> {
        let requests = wanted.iter();
        let requests = requests.map(|(_, own)| (own.key.clone(), asked.request(own, NO_PAGE)));
        let drawn = self.draw_plans(requests.collect(), print, used)?;
        if drawn.pages.is_empty() {
            return Err(none_drawn(drawn.failed));
        }
        let mut said = drawn.said;
        let mut seen: Vec<Option<SeenPlan>> = drawn.seen.into_iter().map(Some).collect();
        let mut sheets = Vec::new();
        let shared = Shared::new(true);
        for own in drawn.pages {
            let range = own.page.plans.clone();
            let inputs = drawn.inputs.get(range.clone()).unwrap_or_default();
            let requests: Vec<&Request> = inputs.iter().map(|(_, request, _)| request).collect();
            let drawing = Drawing::of_several(&requests, &own.sheet, own.paper);
            let drawing = drawing.ok_or_else(|| {
                refused(
                    "The plans cannot be kept.",
                    "Die Pläne lassen sich nicht aufbewahren.",
                )
            })?;
            let name = one_line(&own.page.name);
            let drawing = Drawing {
                title: Some(name.clone()),
                name,
                ..drawing
            };
            let key = inputs.first().map(|(key, ..)| key);
            let first = wanted.iter().find(|(_, own)| Some(&own.key) == key);
            let mut plans = Vec::new();
            for (at, (key, request, input)) in range.zip(inputs) {
                if let Some(plan) = seen.get_mut(at).and_then(Option::take) {
                    let notes = said.remove(key).unwrap_or_default();
                    plans.push((plan, notes, self.origins_of(request, input, &shared)));
                }
            }
            sheets.push(NewSheet {
                drawing: self.history.state().with_its_storeys(drawing),
                plans,
                keys: inputs.iter().map(|(key, ..)| key.clone()).collect(),
                first: first.map_or(0, |(at, _)| *at),
            });
        }
        Ok((sheets, drawn.notes, drawn.failed))
    }

    /// Keeps the pictures of sheets that were just made. Answers what there is to say about them.
    fn tell_sheets(
        &mut self,
        ids: &[u64],
        plans: Vec<Vec<(SeenPlan, Vec<Message>, Origins)>>,
    ) -> Vec<Said> {
        let mut said = Vec::new();
        // The first ones are looked at first, and only the pictures of the last ones stay.
        for (id, plans) in ids.iter().zip(plans).rev() {
            let Some(drawing) = self.history.state().drawings.get(*id).cloned() else {
                continue;
            };
            if let Ok(asks) = self.asked_for(&drawing) {
                let all = asks.iter().cloned().zip(plans);
                let all = all.map(|(ask, (plan, notes, origins))| (ask, plan, (notes, origins)));
                if let Some(seen) = Seen::several(all.collect()) {
                    self.keep_seen(*id, asks, Arc::new(seen));
                }
            }
            if let Ok(page) = self.page_now(&drawing) {
                said.push((drawing.name.clone(), page.drawn.notices.clone()));
            }
        }
        said.reverse();
        said
    }

    /// Puts new sheets into the drawing as a set of their own.
    fn keep_set(
        &mut self,
        (label, name): (Message, &str),
        sheets: Vec<NewSheet>,
        asked: Asked,
        gone: Vec<String>,
    ) -> Result<Outcome, CommandError> {
        self.need_room(sheets.len(), 1)?;
        let others = self.history.state().drawings.sets().iter();
        let others = others.filter(|set| set.permit.is_some());
        let mut others = others.map(|set| (self.set_said(set), self.set_typed(set)));
        let other = others.next_back();
        let set = PlanSet {
            id: 0,
            name: self.free_set_name(name, None),
            plans: Vec::new(),
            permit: Some(asked),
            without: Vec::new(),
            rest: BTreeMap::new(),
        };
        let name = set.name.clone();
        let (mut drawings, mut plans) = (Vec::new(), Vec::new());
        for own in sheets {
            let name = self.free_name(&own.drawing.name);
            drawings.push(Drawing {
                name,
                ..own.drawing
            });
            plans.push(own.plans);
        }
        let count = said_sheets(drawings.len());
        let names = drawings.iter().map(|own| own.name.as_str());
        let names = names.collect::<Vec<_>>().join(", ");
        let (mut ids, mut number) = (Vec::new(), 0);
        let mut outcome = self.add_drawings(label, |doc, _| {
            doc.printed_plans.retain(|key, _| !gone.contains(key));
            let drawings = drawings.into_iter();
            ids = drawings.map(|own| doc.drawings.add(own)).collect();
            number = doc.drawings.add_set(PlanSet {
                plans: ids.clone(),
                ..set
            });
        })?;
        outcome.value = json!({ "set": number, "drawings": ids });
        // No other set has its name.
        let mut notes = vec![Message::new(
            format!("Plan set “{name}” with {} made: {names}.", count.0),
            format!("Plansatz „{name}“ mit {} angelegt: {names}.", count.1),
        )];
        notes.extend(other.map(|((set_en, set_de), set)| {
            let [en, de] = adds_missing(&set);
            let note = Message::new(
                format!(
                    "Plan set {set_en} for the permit is there already. {en} adds what it does not have."
                ),
                format!(
                    "Für den Bauantrag gibt es schon den Plansatz {set_de}. „{de}“ ergänzt, was ihm fehlt."
                ),
            );
            note.with_line(en, de)
        }));
        notes.extend(once(&self.tell_sheets(&ids, plans)));
        notes.append(&mut outcome.notes);
        outcome.notes = notes;
        Ok(outcome)
    }

    pub(in super::super) fn drawing_permit(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        if let Some(set) = args.text("set").filter(|own| !own.trim().is_empty()) {
            return self.permit_set_now(args, &self.set_called(set)?);
        }
        let (language, german) = self.plan_language(args);
        let asked = Asked::of(args, german)?;
        let plans = self.permit_plans(&asked)?;
        let wanted: Vec<(usize, Wanted)> = plans.wanted.into_iter().enumerate().collect();
        let used = For::Set {
            others: Vec::new(),
            division: None,
            from: None,
        };
        let print = Print::of(args, language);
        let (sheets, notes, failed) = self.permit_sheets(&asked, &wanted, (print, used))?;
        let name = args.text("name").map(one_line);
        let name = name.filter(|name| !name.is_empty());
        let name = name.unwrap_or_else(|| usual_name(german).to_owned());
        let label = Message::new("Plans for a permit", "Pläne für den Bauantrag");
        let mut outcome = self.keep_set((label, &name), sheets, asked, Vec::new())?;
        outcome.notes.extend(notes);
        outcome.notes.extend(failed.iter().map(said_undrawn));
        outcome.notes.extend(plans.notes);
        Ok(outcome)
    }

    /// Brings a set for a permit up to date: adds what the house has now and the set does not, and takes over what somebody
    /// wants otherwise for all of its plans. What was changed by hand stays.
    fn permit_set_now(&mut self, args: &Args, set: &PlanSet) -> Result<Outcome, CommandError> {
        let (id, name) = (set.id, &set.name);
        let Some(mut asked) = set.permit.clone() else {
            return Err(refused(
                format!(
                    "The plan set “{name}” was not made for a permit. permitplan without set= makes one."
                ),
                format!(
                    "Der Plansatz „{name}“ ist nicht für einen Bauantrag angelegt. „bauantragplan“ ohne plansatz= legt einen an."
                ),
            ));
        };
        let german = args.choice("language").map(|own| own == "de");
        let is_other = asked.change(args, german)?;
        let had_sections = asked.shows("sections");
        let more = asked.add_views(args);
        // The ground plans show where the sections run.
        let all = &self.history.state().drawings;
        let own = set.plans.iter().filter_map(|id| all.get(*id));
        let own = own.flat_map(|own| own.permits());
        let mut own = own.filter_map(|(_, own)| Some(own.permit?.kind()));
        let has_grounds = own.any(crate::permit::Kind::is_ground);
        drop(own);
        let with_marks = has_grounds && !had_sections && asked.shows("sections");
        let is_changed = is_other || with_marks;
        // Says why, if nothing is built any more.
        let plans = self.permit_plans(&asked)?;
        let mut next = PlanSet {
            permit: Some(asked.clone()),
            ..set.clone()
        };
        if args.given("stage") {
            for recipe in next.without.iter_mut().filter_map(Value::as_object_mut) {
                set_stage(recipe, &asked);
            }
        }
        let missing = self.missing_in(&next, &more);
        let new_name = args.text("name").map(one_line);
        let new_name = new_name.filter(|own| !own.is_empty() && own != name);
        let of_new = ["scale", "paper", "orientation"];
        let of_new = of_new.into_iter().any(|own| args.given(own));
        let of_new = (of_new && missing.is_empty()).then(|| {
            Message::new(
                "Scale and paper count for new sheets only. plansetup changes a sheet that is there.",
                "Maßstab und Papier gelten nur für neue Blätter. „planeinstellen“ ändert ein vorhandenes.",
            )
        });
        let one_each = args.given("sheets").then(|| {
            Message::new(
                "What a plan set gets later always has a sheet of its own; sheets= counts when a set is made.",
                "Was ein Plansatz später bekommt, steht immer auf einem eigenen Blatt; „je_blatt=“ gilt beim Anlegen.",
            )
        });
        let not_used = of_new.into_iter().chain(one_each);
        let shows_heights = asked.shows("elevations") || asked.shows("sections");
        let heights = shows_heights.then(|| self.heights_of_permit(&asked));
        let heights = heights.unwrap_or_default();
        if missing.is_empty() && !is_changed && new_name.is_none() {
            let said = if more.is_empty() || self.missing_in(&next, &[]).is_empty() {
                Message::new(
                    format!("The plan set “{name}” has every plan that the house asks for."),
                    format!("Der Plansatz „{name}“ hat alle Pläne, die das Haus verlangt."),
                )
            } else {
                Message::new(
                    format!(
                        "The plan set “{name}” has all plans of these kinds that the house asks for."
                    ),
                    format!(
                        "Der Plansatz „{name}“ hat alle Pläne dieser Art, die das Haus verlangt."
                    ),
                )
            };
            return Ok(Outcome {
                value: json!({ "set": id, "drawings": [] }),
                notes: (std::iter::once(said).chain(not_used))
                    .chain(heights)
                    .collect(),
                ..Outcome::default()
            });
        }
        let mut said: Vec<Said> = Vec::new();
        let mut changed = Vec::new();
        if is_changed {
            for plan in &set.plans {
                let own = self.history.state().drawings.get(*plan).cloned();
                let Some(own) = own.filter(|own| own.is_permit()) else {
                    continue;
                };
                let turns = set
                    .permit
                    .as_ref()
                    .is_some_and(|own| own.closed != asked.closed);
                changed.push(self.asked_anew(&own, (&asked, turns), &mut said)?);
            }
        }
        let (mut sheets, mut notes) = (Vec::new(), not_used.collect::<Vec<_>>());
        if !missing.is_empty() {
            let all = &self.history.state().drawings;
            let there = set.plans.iter().filter_map(|id| all.get(*id));
            let there: Vec<&Drawing> = there.map(Arc::as_ref).collect();
            let from = there.iter().find(|own| own.is_permit());
            let from: Option<Paper> = from.map(|own| own.paper());
            let others = there.iter().flat_map(|own| own.permits());
            let used = For::Set {
                others: others.filter_map(|(_, own)| own.permit).collect(),
                // Each on a sheet of its own.
                division: Some(vec![1; missing.len()]),
                from,
            };
            let print = print_of(args, &asked);
            let of_new = Asked {
                scale: args
                    .choice("scale")
                    .filter(|_| args.given("scale"))
                    .and_then(|own| own.parse().ok())
                    .unwrap_or(asked.scale),
                ..asked.clone()
            };
            let (new, said, failed) = self.permit_sheets(&of_new, &missing, (print, used))?;
            sheets = new;
            notes.extend(said);
            notes.extend(failed.iter().map(said_undrawn));
            self.need_room(sheets.len(), 0)?;
        }
        // Where the new sheets go: after the last one that shows something before them.
        let place = |own: &Drawing| {
            let shown: Vec<Request> = own.permits().map(|(_, own)| own).collect();
            let places = plans.wanted.iter().enumerate().filter(|(_, wanted)| {
                let mut shown = shown.iter();
                shown.any(|own| is_same(own, wanted.kind(), &wanted.scope))
            });
            places.map(|(at, _)| at).max()
        };
        let all = &self.history.state().drawings;
        let order = set.plans.iter();
        let mut order: Vec<(Result<u64, usize>, Option<usize>)> = order
            .map(|id| (Ok(*id), all.get(*id).and_then(|own| place(own))))
            .collect();
        let (mut drawings, mut seen) = (Vec::new(), Vec::new());
        for (at, own) in sheets.into_iter().enumerate() {
            drawings.push(own.drawing);
            seen.push(own.plans);
            let after = order
                .iter()
                .rposition(|(_, place)| place.is_some_and(|place| place < own.first));
            let to = after.map(|at| at + 1).or_else(|| {
                // Before those that come later, else at the end.
                order.iter().position(|(_, place)| place.is_some())
            });
            let to = to.unwrap_or(order.len());
            order.insert(to, (Err(at), Some(own.first)));
        }
        for own in &mut drawings {
            own.name = self.free_name(&own.name);
        }
        let names: Vec<String> = drawings.iter().map(|own| own.name.clone()).collect();
        let label = Message::new("Plans for a permit", "Pläne für den Bauantrag");
        let mut ids: Vec<u64> = Vec::new();
        let called = new_name.map(|own| self.free_set_name(&own, Some(id)));
        let mut outcome = self.add_drawings(label, |doc, _| {
            let mut next = PlanSet {
                name: called.unwrap_or(next.name),
                ..next
            };
            for own in changed {
                doc.drawings.put(own);
            }
            for own in drawings {
                ids.push(doc.drawings.add(own));
            }
            for id in &ids {
                if let Some(own) = doc.drawings.get(*id) {
                    next.take_in(own);
                }
            }
            let order = order.into_iter().filter_map(|(own, _)| match own {
                Ok(id) => Some(id),
                Err(at) => ids.get(at).copied(),
            });
            next.plans = order.collect();
            doc.drawings.put_set(next);
        })?;
        outcome.value = json!({ "set": id, "drawings": ids });
        let mut all_notes = Vec::new();
        if !ids.is_empty() {
            let count = said_sheets(ids.len());
            let names = names.join(", ");
            all_notes.push(Message::new(
                format!("{} added to the plan set: {names}.", count.0),
                format!(
                    "Plansatz ergänzt um {} {}: {names}.",
                    ids.len(),
                    plural(ids.len(), "Blatt", "Blätter")
                ),
            ));
        } else if is_other {
            all_notes.push(Message::new(
                format!("The plans of “{name}” are changed."),
                format!("Die Pläne von „{name}“ sind geändert."),
            ));
        }
        if with_marks {
            all_notes.push(Message::new(
                "The ground plans of the set show now where the sections run.",
                "Die Grundrisse des Plansatzes zeigen jetzt, wo die Schnitte verlaufen.",
            ));
        }
        said.extend(self.tell_sheets(&ids, seen));
        all_notes.extend(once(&said));
        all_notes.append(&mut outcome.notes);
        all_notes.extend(notes);
        all_notes.extend(heights);
        outcome.notes = all_notes;
        Ok(outcome)
    }

    /// What the sets of these sheets say of their heights, once for each set, if a section or an elevation is among them.
    pub(in super::super) fn heights_of_sets<'a>(
        &self,
        sheets: impl Iterator<Item = &'a Drawing>,
    ) -> Vec<Message> {
        let mut sets: Vec<&PlanSet> = Vec::new();
        for sheet in sheets {
            let kinds = sheet.permits().filter_map(|(_, own)| own.permit);
            let mut kinds = kinds.map(|own| own.kind());
            let set = self.history.state().drawings.set_of(sheet.id);
            let set = set.filter(|own| sets.iter().all(|known| known.id != own.id));
            sets.extend(set.filter(|_| kinds.any(|own| !own.is_ground())));
        }
        let mut notes: Vec<Message> = Vec::new();
        for asked in sets.into_iter().filter_map(|own| own.permit.as_ref()) {
            // Two sets of one house say the same.
            let own = self.heights_of_permit(asked).into_iter();
            let own: Vec<Message> = own.filter(|own| !notes.contains(own)).collect();
            notes.extend(own);
        }
        notes
    }

    /// A sheet of a permit whose plans are asked for otherwise, and whether their walls are. Puts what is new to say about
    /// it into `said`.
    fn asked_anew(
        &mut self,
        own: &Arc<Drawing>,
        (asked, turns): (&Asked, bool),
        said: &mut Vec<Said>,
    ) -> Result<Arc<Drawing>, CommandError> {
        let mut next = Drawing::clone(own);
        next.say("german", asked.german);
        let details = own.views.iter().filter(|view| view.is_detail());
        let details = details.map(|view| {
            let keeps =
                view.scale.unwrap_or(own.scale) <= SHOWS_PARTS || view.show.layers.is_some();
            let goes = match (turns, keeps) {
                (false, _) => Goes::Stays,
                (true, true) => Goes::KeepsParts,
                (true, false) => Goes::With,
            };
            (source_of(&view.id).0, goes)
        });
        let details: BTreeMap<u64, Goes> = details.collect();
        for (source, recipe) in next.recipes_mut() {
            write(recipe, asked, details.get(&source).copied());
        }
        let old = self.page_now(own);
        let stood = old.as_ref().map(|page| page.seen.stands());
        if let (Ok(stood), Ok(seen)) = (stood, self.seen_now(&next)) {
            stand_still(&mut next, &stood, &seen.stands());
        }
        let next = Arc::new(next);
        match (self.page_now(&next), old) {
            (Ok(page), Ok(old)) => {
                let new = page.drawn.notices.iter();
                let new = new.filter(|note| !old.drawn.notices.contains(note));
                said.push((own.name.clone(), new.cloned().collect()));
            }
            // It could not be drawn before either.
            (_, Err(_)) => {}
            (Err(error), Ok(_)) => return Err(error),
        }
        Ok(next)
    }

    /// Takes the whole permit that was printed last into the list of plans, divided as it was printed. What cannot be drawn
    /// any more is left out, and its print stays known. `meant` is the key of the plan that somebody named, or any.
    pub(in super::super) fn keep_permit(
        &mut self,
        args: &Args,
        meant: &str,
    ) -> Result<Outcome, CommandError> {
        let is_named = args.text("plan").is_some_and(|own| !own.trim().is_empty());
        let all = &self.history.state().printed_plans;
        let mut printed: Vec<(&String, Request, &PrintedPlan)> = Vec::new();
        for (key, own) in all.iter().filter(|(_, own)| is_of_permit(own)) {
            let request = serde_json::from_value::<Request>(own.request.clone());
            let request = request.map_err(|_| from_newer())?;
            printed.push((key, request, own));
        }
        let page = |own: &Request| own.permit.map_or(0, |ask| ask.page()[0]);
        printed.sort_by_key(|(_, own, _)| page(own));
        let requests: Vec<&Request> = printed.iter().map(|(_, own, _)| own).collect();
        let nothing = || {
            refused(
                "Nothing of the printed plans for the permit is left in the drawing.",
                "Von den gedruckten Plänen für den Bauantrag ist in der Zeichnung nichts mehr da.",
            )
        };
        let mut asked = Asked::of_prints(&requests).ok_or_else(nothing)?;
        let mut pages: Vec<usize> = requests.iter().map(|own| page(own)).collect();
        let count = pages.len();
        pages.dedup();
        asked.single = count > 1 && pages.len() == count;
        // On the paper that it was printed on, as far as somebody chose one.
        let mut papers = printed.iter().filter_map(|(.., own)| own.paper.clone());
        asked.paper = papers.find(|own| paper_named(own).is_some());
        let ways = printed.iter();
        let mut ways = ways.filter_map(|(.., own)| own.orientation.clone());
        asked.orientation =
            ways.find(|own| orientation_key(orientation_named(own)) == Some(own.as_str()));
        asked.on_paper(args);
        let plans = self.permit_plans(&asked)?;
        // With the page that each was printed on, and whether that is still right.
        let shared = Shared::new(false);
        let mut wanted: Vec<(usize, bool, (usize, Wanted))> = Vec::new();
        // The keys of the prints by those that the plans have now, and what is not there any more.
        let mut known: BTreeMap<String, String> = BTreeMap::new();
        let mut lost: Vec<(&String, &Request, Message)> = Vec::new();
        let mut live: Vec<Option<(usize, Wanted)>> =
            plans.wanted.into_iter().enumerate().map(Some).collect();
        for (key, request, print) in &printed {
            let is_it = |own: &Wanted| own.key == **key || is_same(request, own.kind(), &own.scope);
            let mut found = live.iter_mut();
            let found = found.find(|own| own.as_ref().is_some_and(|(_, own)| is_it(own)));
            match (found, self.kept_input(request, &shared)) {
                (_, Err(error)) => lost.push((key, request, why(&error))),
                (None, Ok(_)) => {
                    let why = Message::new("it shows nothing any more", "er zeigt nichts mehr");
                    lost.push((key, request, why));
                }
                (Some(found), Ok((now, _))) => {
                    let is_right = self
                        .history
                        .state()
                        .print_state(&print.fingerprint, &now.fingerprint())
                        == crate::plan_sheets::drawing_list::State::Current;
                    if let Some(own) = found.take() {
                        known.insert(own.1.key.clone(), (*key).clone());
                        wanted.push((page(request), is_right, own));
                    }
                }
            }
        }
        let not_kept = |name: &str, why: &Message| {
            refused(
                format!("“{name}” cannot be kept: {}", why.en),
                format!("„{name}“ lässt sich nicht behalten: {}", why.de),
            )
        };
        let is_meant = |own: &&(&String, &Request, Message)| is_named && own.0 == meant;
        if let Some((_, request, why)) = lost.iter().find(is_meant) {
            return Err(not_kept(&request.name, why));
        }
        if wanted.is_empty() {
            return Err(nothing());
        }
        wanted.sort_by_key(|(page, _, (at, _))| (*page, *at));
        let sizes = wanted.chunk_by(|a, b| a.0 == b.0);
        let right: Vec<(usize, bool)> = sizes
            .map(|own| (own.len(), own.iter().all(|(_, is_right, _)| *is_right)))
            .collect();
        let wanted: Vec<(usize, Wanted)> = wanted.into_iter().map(|(.., own)| own).collect();
        let used = For::Set {
            others: Vec::new(),
            division: Some(right.iter().map(|(size, _)| *size).collect()),
            from: None,
        };
        let print = print_of(args, &asked);
        let (mut sheets, notes, failed) = self.permit_sheets(&asked, &wanted, (print, used))?;
        let is_as_printed = sheets.len() == right.len();
        for (own, (_, is_right)) in sheets.iter_mut().zip(right) {
            let now = self.print_state_with(&own.drawing, &shared);
            let now = now.filter(|_| is_right && is_as_printed);
            match now {
                Some(now) => {
                    own.drawing.printed = Some(self.history.state().stamp(&now.whole, false));
                    own.drawing.printed_parts = now.parts;
                }
                None => own.drawing.printed = Some(OUT_OF_DATE.to_owned()),
            }
        }
        // The print of what is not kept stays known.
        let drawn = sheets.iter().flat_map(|own| &own.keys);
        let gone: Vec<String> = drawn.filter_map(|key| known.get(key).cloned()).collect();
        if let (true, Some((_, why))) = (
            is_named && !gone.iter().any(|own| own == meant),
            failed.first(),
        ) {
            let name = printed.iter().find(|(key, ..)| *key == meant);
            return Err(not_kept(name.map_or(meant, |(_, own, _)| &own.name), why));
        }
        let lost = lost
            .into_iter()
            .map(|(_, own, why)| (own.name.clone(), why));
        let lost: Vec<(String, Message)> = lost.chain(failed).collect();
        let label = Message::new("Keep plans", "Pläne behalten");
        let name = usual_name(asked.german);
        let mut outcome = self.keep_set((label, name), sheets, asked, gone)?;
        outcome.notes.extend(lost.iter().map(|(name, why)| {
            Message::new(
                format!(
                    "“{name}” is not kept, and its print stays known: {}",
                    why.en
                ),
                format!(
                    "„{name}“ wird nicht behalten, sein Druck bleibt vermerkt: {}",
                    why.de
                ),
            )
        }));
        outcome.notes.extend(notes);
        outcome.notes.extend(plans.notes);
        Ok(outcome)
    }
}

/// Whether it is one of the plans of a permit.
pub(in super::super) fn is_of_permit(own: &PrintedPlan) -> bool {
    own.request.get("permit").is_some_and(|own| !own.is_null())
}

fn usual_name(german: bool) -> &'static str {
    if german {
        "Bauantrag"
    } else {
        "Building permit"
    }
}

/// How new sheets of a set are drawn: as somebody says now, or as the set was made.
fn print_of(args: &Args, asked: &Asked) -> Print {
    let now = Print::of(args, asked.language());
    let orientation = orientation_named(asked.orientation.as_deref().unwrap_or_default());
    Print {
        paper: now.paper.or(asked.paper.as_deref().and_then(paper_named)),
        orientation: if args.given("orientation") {
            now.orientation
        } else {
            orientation
        },
        together: if args.given("sheets") {
            now.together
        } else {
            !asked.single
        },
        ..now
    }
}
