//! What the commands `drawing.*` do. Each of them draws the plan as it would become before anything changes, so that one
//! that cannot be drawn is refused.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use frato_command::{CommandError, Message, Outcome, plural};
use frato_drawing::{
    Language, Moves, Orientation, Paper, SeenPlan, Sheet, SheetView, Thing, ThingKind,
};
use frato_geom::DVec2;
use frato_timber::Model;
use serde_json::{Value, json};

use super::fasteners::{self, Look};
use super::hold::seen_from;
use super::in_line::{LINES, Line};
use super::of_part::refuse_on_part;
use super::own::copying::with_members;
use super::own::{Kind, whole_in};
use super::own_commands::{on_paper, take_writing};
use super::picture::{Page, language_of, undrawn, why};
use super::places::{lined_up, lost_lines, smaller_scales};
use super::plan_sets::{is_of_permit, named_first, said_asleep};
use super::seen::{Ask, HEAD, Print as SeenPrint, Seen};
use super::stored::{
    Change, Drawing, FARTHEST, MAX_NAME, MOST_CHANGES, MOST_DRAWINGS, Placed, SCALES, is_row,
    one_line, source_of,
};
use super::views::named_view;
use super::words::{
    OnSheet, kind_key, leaving_out, listed, own_name, said_shortened, thing_name, true_size,
    written,
};
use crate::commands::refused;
use crate::doc::Doc;
use crate::params::{Args, bad, need};
use crate::permit::Shared;
use crate::plan_sheets::{PrintedPlan, Request, Scope, lists_behind, on_the_best_paper};
use crate::session::Session;
use crate::sheets::{Format, Print, block_note, files_note, paper_key, paper_named, write_sheets};

/// Most lines of an answer in words.
const MOST_LINES: usize = 60;
/// An answer names so many new plans one by one, and so many plans with one kind of remark.
const MOST_SINGLE: usize = 5;
/// Most kinds of remarks that an answer about many plans gives.
const MOST_KINDS: usize = 12;

/// What `drawing.keep` can take.
enum Printed {
    Plan(String, Box<PrintedPlan>),
    /// The sheets of a part number.
    Part(u32),
    /// Those of all numbers.
    Parts,
}

/// This name, or the same with a number behind it if that is taken.
pub(super) fn free_among(wanted: &str, is_taken: impl Fn(&str) -> bool) -> String {
    if !is_taken(wanted) {
        return wanted.to_owned();
    }
    let mut names = (2..).map(|number| {
        let number = format!(" {number}");
        let room = MAX_NAME.saturating_sub(number.len());
        let own: String = wanted.chars().take(room).collect();
        own.trim_end().to_owned() + &number
    });
    let free = names.find(|name| !is_taken(name));
    free.unwrap_or_else(|| wanted.to_owned())
}

pub(super) fn from_newer() -> CommandError {
    refused(
        "This plan was printed by a newer version of FratoCAD, which can keep it.",
        "Dieser Plan wurde von einer neueren Version von FratoCAD gedruckt, nur die kann ihn behalten.",
    )
}

impl Session {
    /// The plan a command is about: the one that is named, or the only one.
    pub(super) fn drawing_of(&self, args: &Args) -> Result<Arc<Drawing>, CommandError> {
        let all = &self.history.state().drawings;
        if let Some(id) = args.count("drawing") {
            return self.drawing_numbered(id, "drawing");
        }
        let mut only = all.iter().take(2);
        if let (Some(own), None) = (only.next(), only.next()) {
            return Ok(self.as_it_lies(own));
        }
        let list = self.numbered_drawings();
        Err(bad(
            "drawing",
            format!("say which plan is meant: {list}"),
            format!("Welcher Plan ist gemeint: {list}"),
        ))
    }

    /// The plan with the number that a parameter gives.
    pub(super) fn drawing_numbered(
        &self,
        id: usize,
        param: &str,
    ) -> Result<Arc<Drawing>, CommandError> {
        let all = &self.history.state().drawings;
        let own = u64::try_from(id).ok().and_then(|id| all.get(id));
        own.map(|own| self.as_it_lies(own)).ok_or_else(|| {
            let list = self.numbered_drawings();
            bad(
                param,
                format!("there is no plan {id}; there are {list}"),
                format!("Es gibt keinen Plan {id}; es gibt {list}"),
            )
        })
    }

    /// The plans with their numbers, for a message.
    fn numbered_drawings(&self) -> String {
        let all = self.history.state().drawings.iter();
        let mut list: Vec<String> = all
            .take(MOST_LINES)
            .map(|own| format!("{} {}", own.id, own.name))
            .collect();
        if self.history.state().drawings.len() > MOST_LINES {
            list.push("…".to_owned());
        }
        list.join(", ")
    }

    /// A name that no other plan has: with a number behind it if there is one.
    pub(super) fn free_name(&self, wanted: &str) -> String {
        self.free_name_beside(wanted, |_| false)
    }

    /// The same beside others that are not in the drawing yet.
    pub(super) fn free_name_beside(&self, wanted: &str, is_new: impl Fn(&str) -> bool) -> String {
        let all = &self.history.state().drawings;
        free_among(wanted, |name| {
            is_new(name) || all.iter().any(|own| own.name == name)
        })
    }

    /// The highest number that a plan of this drawing had so far, also one that was undone.
    fn last_drawing(&self) -> u64 {
        let own = self.last_drawing.filter(|own| own.0 == self.drawing());
        let own = own.map(|own| own.1).unwrap_or_default();
        own.max(self.history.state().drawings.last())
    }

    /// The same as [`Session::edit`] for what gives numbers to plans. None is given twice, not even after undo: tabs and
    /// what was typed go by them.
    pub(super) fn add_drawings(
        &mut self,
        label: Message,
        change: impl FnOnce(&mut Doc, &mut Outcome),
    ) -> Result<Outcome, CommandError> {
        let last = self.last_drawing();
        let outcome = self.edit(label, None, |doc, outcome| {
            doc.drawings.count_on_from(last);
            change(doc, outcome);
            Ok(())
        })?;
        self.last_drawing = Some((self.drawing(), self.history.state().drawings.last()));
        Ok(outcome)
    }

    /// A plan to put things on. No number is given twice, not even after undo: what was copied or typed goes by them.
    pub(super) fn to_put_on(&self, old: &Drawing) -> Drawing {
        let mut next = old.clone();
        let last = self.last_things.get(&(self.drawing(), old.id));
        next.count_on_from(last.copied().unwrap_or_default());
        next
    }

    /// Whether so many more plans and sets of plans can be made. Sets get numbers from the same row.
    pub(super) fn need_room(&self, plans: usize, sets: usize) -> Result<(), CommandError> {
        let last = self.last_drawing();
        let drawings = &self.history.state().drawings;
        if drawings.len().saturating_add(plans) > MOST_DRAWINGS {
            return Err(refused(
                format!("A drawing keeps {MOST_DRAWINGS} plans at most."),
                format!("Eine Zeichnung hält höchstens {MOST_DRAWINGS} Pläne."),
            ));
        }
        if !drawings.have_numbers(plans.saturating_add(sets), last) {
            return Err(refused(
                "This drawing has no numbers left for new plans and plan sets.",
                "In dieser Zeichnung sind die Nummern für neue Pläne und Plansätze aufgebraucht.",
            ));
        }
        Ok(())
    }

    /// Draws a plan for the first time and takes over how it lies.
    pub(super) fn first_drawn(
        &mut self,
        mut request: Request,
        print: Print,
        shared: &Shared,
    ) -> Result<(Drawing, Ask, Arc<Seen>), CommandError> {
        request.number = self.number_now(&request);
        let (input, notes) = self.input_to_keep(&mut request, shared)?;
        let plan = SeenPlan::new(Arc::new(input), language_of(&request));
        let plan = plan.map_err(|error| undrawn(&error))?;
        let candidates = match request.scope {
            // As the sheets of single parts are printed.
            Scope::Part(_) => self.papers(print, &[Paper::A4]),
            _ => self.papers(print, &[Paper::A3, Paper::A2, Paper::A1]),
        };
        let drawn = on_the_best_paper(&request, &plan, &candidates);
        let (at, sheet) = drawn.map_err(|error| undrawn(&error))?;
        let paper = candidates.get(at).map_or(Paper::A3, |own| own.paper);
        let mut drawing = Drawing::of(&request, &sheet, paper).ok_or_else(|| {
            refused(
                "The plan cannot be kept.",
                "Der Plan lässt sich nicht aufbewahren.",
            )
        })?;
        let origins = self.origins_of(&request, plan.input(), shared);
        let ask = Ask::only(request);
        let seen = Seen::only(ask.clone(), plan, (notes, origins));
        drawing.remember_sides(&seen, &self.history.state().model);
        drawing.know_views(&seen);
        drawing.know_equals(&seen, true);
        Ok((drawing, ask, Arc::new(seen)))
    }

    pub(super) fn drawing_new(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        if args.choice("sheathing") == Some("rows")
            && (args.given("parts")
                || args
                    .choices("views")
                    .is_some_and(|views| views == ["isometric"]))
        {
            return Err(no_rows());
        }
        let (language, _) = self.plan_language(args);
        let print = Print::of(args, language);
        if let Some(ids) = args.elements("parts") {
            let ids = ids.iter().map(|id| id.0).collect();
            return self.keep_parts(args, &ids, print);
        }
        let is_named = args
            .text("name")
            .is_some_and(|name| !name.trim().is_empty());
        let mut asked = self.asked_plan(args)?;
        asked.fasteners = fasteners::Ask::of(args);
        asked.sheathing = args
            .choice("sheathing")
            .filter(|v| *v == "rows")
            .map(str::to_owned);
        let asked = self.plan_of_the_whole(asked, is_named);
        let (requests, has_layers) = self.plans_to_keep(asked);
        if requests.is_empty() {
            return Err(refused(
                "None of these parts is a layer of a wall, a floor or a roof.",
                "Keines dieser Teile ist eine Schicht einer Wand, einer Decke oder eines Dachs.",
            ));
        }
        let mut outcome = self.keep_new(requests, print)?;
        if has_layers {
            outcome.notes.push(Message::new(
                "The layers of the wall are not on this plan; drawplan layers=layers makes plans of them.",
                "Die Schichten sind nicht auf diesem Plan; „planzeichnen inhalt=schichten“ legt Pläne davon an.",
            ));
        }
        Ok(outcome)
    }

    /// The ground plans of the storeys, one kept plan for each.
    pub(super) fn drawing_ground_plan(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let (language, _) = self.plan_language(args);
        let picked = args.elements("elements").filter(|own| !own.is_empty());
        let requests = self.ground_plans(args, picked)?;
        let there = |request: &Request| {
            let all = self.history.state().drawings.iter();
            let mut all = all.filter(|own| {
                // Those of a permit show closed walls.
                own.request().is_some_and(|own| {
                    own.ground
                        .as_ref()
                        .zip(request.ground.as_ref())
                        .is_some_and(|(a, b)| a.stage == b.stage)
                        && own.permit.is_none()
                        && own.scope == request.scope
                })
            });
            all.next()
                .map(|own| (own.id, format!("{} {}", own.id, own.name)))
        };
        let (mut new, mut kept) = (Vec::new(), Vec::new());
        for (_, request) in requests {
            match there(&request) {
                Some(own) => kept.push(own),
                None => new.push(request),
            }
        }
        let (ids, kept): (Vec<u64>, Vec<String>) = kept.into_iter().unzip();
        let kept = kept.join(", ");
        let missing = self
            .said_on_no_ground_plan(args)
            .filter(|_| picked.is_none());
        if new.is_empty() {
            // Nothing changes, but whoever asks wants to see it: the window goes to the plan in the answer.
            let said = Message::new(
                format!(
                    "The ground plan is kept already: {kept}. plancopy makes another one from it."
                ),
                format!(
                    "Den Grundriss gibt es schon als Plan: {kept}. „plankopie“ macht daraus einen weiteren."
                ),
            );
            return Ok(Outcome {
                value: with_ids(&ids),
                notes: std::iter::once(said).chain(missing).collect(),
                ..Outcome::default()
            });
        }
        let mut outcome = self.keep_new(new, Print::of(args, language))?;
        if !kept.is_empty() {
            outcome.notes.push(Message::new(
                format!("Kept already: {kept}."),
                format!("Schon als Plan da: {kept}."),
            ));
        }
        outcome.notes.extend(missing);
        Ok(outcome)
    }

    /// Draws these plans and keeps them in one step.
    fn keep_new(&mut self, requests: Vec<Request>, print: Print) -> Result<Outcome, CommandError> {
        self.need_room(requests.len(), 0)?;
        let mut made = Vec::new();
        let shared = Shared::new(true);
        for mut request in requests {
            request.name = self.free_name(&one_line(&request.name));
            made.push(self.first_drawn(request, print, &shared)?);
        }
        self.keep_made(made, None)
    }

    /// Keeps plans that were drawn for the first time. Sheets of single parts go into the set of those; the name is for a
    /// new one.
    pub(super) fn keep_made(
        &mut self,
        made: Vec<(Drawing, Ask, Arc<Seen>)>,
        of_parts: Option<String>,
    ) -> Result<Outcome, CommandError> {
        let (drawings, seen): (Vec<_>, Vec<_>) = made
            .into_iter()
            .map(|(drawing, ask, seen)| (drawing, (ask, seen)))
            .unzip();
        let label = Message::new("New plan", "Neuer Plan");
        let mut outcome = self.add_drawings(label, |doc, outcome| {
            let ids: Vec<u64> = drawings
                .into_iter()
                .map(|own| doc.drawings.add(own))
                .collect();
            outcome.value = with_ids(&ids);
            if let Some(name) = of_parts {
                doc.gather_parts(&ids, name);
            }
            let set = ids.first().and_then(|id| doc.drawings.set_of(*id));
            if let Some((set, value)) = set.zip(outcome.value.as_object_mut()) {
                value.insert("set".to_owned(), json!(set.id));
            }
        })?;
        self.tell_made(&mut outcome, seen);
        Ok(outcome)
    }

    /// Keeps the pictures of the plans that were just made, and says what they are and what is wrong with them.
    fn tell_made(&mut self, outcome: &mut Outcome, seen: Vec<(Ask, Arc<Seen>)>) {
        let all = &self.history.state().drawings;
        let new = all.iter().skip(all.len().saturating_sub(seen.len()));
        let new: Vec<Arc<Drawing>> = new.cloned().collect();
        let set = new.first().and_then(|own| all.set_of(own.id));
        let set = set.map(|set| (self.set_said(set), set.plans.len()));
        let remarks = self.remarks_of(seen);
        let mut notes = Vec::new();
        if new.len() > MOST_SINGLE {
            notes.push(said_several(&new, set.map(|(name, _)| name), &remarks));
            notes.extend(summed(remarks));
        } else {
            for own in &new {
                notes.push(said_made(own));
                let on_it = remarks.iter().filter(|(name, _)| *name == own.name);
                // Of several plans each remark says which one it is about.
                notes.extend(on_it.map(|(name, note)| match new.len() {
                    ..=1 => note.clone(),
                    _ => Message {
                        en: format!("“{name}”: {}", note.en),
                        de: format!("„{name}“: {}", note.de),
                        ..note.clone()
                    },
                }));
            }
            notes.extend(set.map(|((en, de), count)| {
                Message::new(
                    format!(
                        "In the plan set {en}, which has {count} {} now.",
                        plural(count, "sheet", "sheets")
                    ),
                    format!(
                        "Im Plansatz {de}, der jetzt {count} {} hat.",
                        plural(count, "Blatt", "Blätter")
                    ),
                )
            }));
        }
        notes.append(&mut outcome.notes);
        outcome.notes = notes;
    }

    /// Keeps the pictures of the plans that were just made, and gives what there is to say about them, each with the name of
    /// its plan.
    pub(super) fn remarks_of(&mut self, seen: Vec<(Ask, Arc<Seen>)>) -> Vec<(String, Message)> {
        let all = &self.history.state().drawings;
        let new = all.iter().skip(all.len().saturating_sub(seen.len()));
        let new: Vec<Arc<Drawing>> = new.cloned().collect();
        let mut remarks = Vec::new();
        for (drawing, (ask, seen)) in new.iter().zip(seen) {
            self.keep_seen(drawing.id, vec![ask], seen);
            if let Ok(page) = self.page_now(drawing) {
                let said = page.drawn.notices.iter().cloned();
                remarks.extend(said.map(|note| (drawing.name.clone(), note)));
            }
        }
        remarks
    }

    pub(super) fn drawing_keep(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let (key, printed) = match self.printed_plan(args.text("plan"))? {
            Printed::Plan(key, plan) => (key, plan),
            Printed::Part(number) => return self.keep_printed_parts(args, &[number]),
            Printed::Parts => {
                let numbers = self.history.state().printed.keys();
                let numbers: Vec<u32> = numbers.copied().collect();
                return self.keep_printed_parts(args, &numbers);
            }
        };
        if is_of_permit(&printed) {
            return self.keep_permit(args, &key);
        }
        let Ok(mut request) = serde_json::from_value::<Request>(printed.request.clone()) else {
            return Err(from_newer());
        };
        self.resolve_ground_print(&printed, &mut request)
            .map_err(CommandError::Refused)?;
        if request.load.is_some() {
            return Err(refused(
                "A plan of a load belongs to the load plan and cannot be kept by itself yet.",
                "Ein Ladeplan gehört zur Verladung und lässt sich noch nicht einzeln behalten.",
            ));
        }
        self.need_room(1, 0)?;
        request.name = self.free_name(&one_line(&request.name));
        let print = Print::of(args, language_of(&request));
        let (drawing, ask, seen) = self.first_drawn(request, print, &Shared::new(true))?;
        let drawing = Drawing {
            printed: Some(printed.fingerprint),
            printed_parts: BTreeMap::new(),
            ..drawing
        };
        let label = Message::new("Keep plan", "Plan behalten");
        let mut outcome = self.add_drawings(label, |doc, outcome| {
            doc.printed_plans.remove(&key);
            outcome.value = with_ids(&[doc.drawings.add(drawing)]);
        })?;
        self.tell_made(&mut outcome, vec![(ask, seen)]);
        Ok(outcome)
    }

    /// A printed plan by its name, or the sheet of a part by its number, or the only one.
    fn printed_plan(&self, wanted: Option<&str>) -> Result<Printed, CommandError> {
        let all = &self.history.state().printed_plans;
        let name = |own: &PrintedPlan| {
            let name = own.request.get("name").and_then(Value::as_str);
            name.unwrap_or_default().trim().to_owned()
        };
        let wanted = wanted.map(str::trim).filter(|text| !text.is_empty());
        let found = all.iter().filter(|(key, own)| {
            wanted.is_none_or(|wanted| {
                *key == wanted || name(own).to_lowercase() == wanted.to_lowercase()
            })
        });
        let mut found: Vec<(&String, &PrintedPlan)> = found.collect();
        // The one of a load may have the same name, and that cannot be kept.
        if found.len() > 1 && wanted.is_some() {
            found.retain(|(_, own)| own.request.get("load").is_none_or(Value::is_null));
        }
        // Those of a permit are kept together. By its name a plan of its own is meant first.
        if found.iter().all(|(_, own)| is_of_permit(own)) {
            found.truncate(1);
        } else if found.len() > 1 && wanted.is_some() {
            found.retain(|(_, own)| !is_of_permit(own));
        }
        if let [(key, own)] = found.as_slice() {
            return Ok(Printed::Plan((*key).clone(), Box::new((*own).clone())));
        }
        // The sheet of a part goes by its part number.
        let parts = &self.history.state().printed;
        let mut numbers = parts.keys().copied();
        let part = match wanted {
            Some(wanted) => numbers.find(|number| number.to_string() == wanted),
            None => numbers
                .next()
                .filter(|_| all.is_empty() && parts.len() == 1),
        };
        if let Some(number) = part {
            return Ok(Printed::Part(number));
        }
        let is_all = wanted.map_or(all.is_empty() && !parts.is_empty(), |wanted| {
            ["parts", "teile"].contains(&wanted.to_lowercase().as_str())
        });
        if is_all {
            return Ok(Printed::Parts);
        }
        let mut names: Vec<String> = all.values().take(MOST_LINES).map(name).collect();
        names.sort();
        let numbers = parts.keys().take(MOST_LINES.saturating_sub(names.len()));
        names.extend(numbers.map(u32::to_string));
        let list = names.join(", ");
        Err(bad(
            "plan",
            format!(
                "say which printed plan is meant, or the part number of a sheet, or parts for all sheets of single parts: {list}"
            ),
            format!(
                "Welcher gedruckte Plan ist gemeint, oder die Positionsnummer eines Blatts, oder „teile“ für alle Einzelteilblätter: {list}"
            ),
        ))
    }

    pub(super) fn drawing_list(&mut self) -> Outcome {
        let doc = self.history.snapshot();
        let views = self.drawing_views();
        let (mut rows, mut lines) = (Vec::new(), BTreeMap::new());
        // What the parts are is found out once for all of them.
        let shared = Shared::new(false);
        for (own, view) in doc.drawings.iter().zip(&views) {
            let scale = self.named_scale(own);
            // Whether it shows the same as then, and whether at least the parts are the same.
            let mut unknown = false;
            let printed = own.printed.as_ref().map(|printed| {
                let now = self.print_state_with(own, &shared);
                use crate::plan_sheets::drawing_list::State;
                let state = now.as_ref().map(|now| doc.print_state(printed, &now.whole));
                unknown = state == Some(State::Unknown);
                let is_same = state == Some(State::Current);
                let has_head = now.as_ref().is_some_and(|now| own.has_head_of(now));
                // The old content still fits but its title block does not.
                let same_content = now.as_ref().is_some_and(|now| {
                    printed
                        .split_once(':')
                        .is_some_and(|(raw, _)| raw == now.whole)
                });
                if !is_same && same_content {
                    return (true, false, true);
                }
                let has_parts = now.is_some_and(|now| own.has_parts_of(&now));
                (is_same, has_head, has_parts)
            });
            let print = printed
                .filter(|_| !unknown)
                .map(|(is_same, has_head, _)| is_same && has_head);
            let waits = self.waits_for(own, &shared);
            let changes = own.count_by_hand() + own.own.len();
            let without = own.shown_views();
            let without = without.filter(|view| !view.show.without.is_empty());
            let without: Vec<&Placed> = without.collect();
            let is_asleep = self.is_asleep(own.id);
            rows.push(json!({
                "drawing": own.id,
                "set": doc.drawings.set_of(own.id).map(|set| set.id),
                "asleep": is_asleep,
                "name": own.name,
                "number": view.number,
                "paper": own.paper,
                "orientation": if own.upright { "upright" } else { "landscape" },
                "scale": scale,
                "changes": changes,
                "views": own.shown_views().map(|view| json!({
                    "view": view.id,
                    "name": view.name,
                    "without": view.show.without.len(),
                })).collect::<Vec<_>>(),
                "printed": printed.is_some(),
                "up_to_date": print,
                "waits": waits.as_ref().map(|why| json!({"en": why.en, "de": why.de})),
            }));
            let print = match printed {
                _ if is_asleep => ("shows nothing any more", "zeigt nichts mehr"),
                _ if unknown => ("print state unknown", "Druckstand unbekannt"),
                None => ("not printed yet", "noch nicht gedruckt"),
                Some((true, true, _)) => ("parts as printed", "Teile wie gedruckt"),
                Some((true, false, _)) => (
                    "title block changed since the print",
                    "Schriftfeld seit dem Druck geändert",
                ),
                Some((.., true)) => (
                    "views changed since the print",
                    "Ansichten seit dem Druck geändert",
                ),
                Some(_) => (
                    "parts changed since the print",
                    "Teile seit dem Druck geändert",
                ),
            };
            let mut left_out = leaving_out(&without);
            if let Some(why) = waits {
                left_out.0.push_str(&format!(". {}", why.en));
                left_out.1.push_str(&format!(". {}", why.de));
            }
            let (id, name, paper) = (own.id, &own.name, &view.paper);
            let line = Message::new(
                format!(
                    "{id}: {name}, {paper}, {}, {changes} {} by hand, {}",
                    scale_words(scale, Language::English),
                    plural(changes, "change", "changes"),
                    print.0
                ) + &left_out.0,
                format!(
                    "{id}: {name}, {paper}, {}, {changes} {} von Hand, {}",
                    scale_words(scale, Language::German),
                    plural(changes, "Änderung", "Änderungen"),
                    print.1
                ) + &left_out.1,
            );
            lines.insert(id, (view.number.clone(), line));
        }
        // The sets first, each with its plans in their order, then the plans that are in none.
        let mut all = Vec::new();
        let mut sets = Vec::new();
        for set in doc.drawings.sets() {
            let (id, name) = (set.id, &set.name);
            let (en, de) = self.set_said(set);
            all.push(Message::new(
                format!("Plan set {en}"),
                format!("Plansatz {de}"),
            ));
            let own = set.plans.iter().filter_map(|plan| lines.remove(plan));
            all.extend(own.map(|(number, line)| {
                Message::new(
                    format!("  {number} – {}", line.en),
                    format!("  {number} – {}", line.de),
                )
            }));
            sets.push(json!({
                "set": id,
                "name": name,
                "drawings": set.plans,
                "permit": set.permit.is_some(),
            }));
        }
        all.extend(lines.into_values().map(|(_, line)| line));
        let lines = all;
        let note = in_lines(&lines).unwrap_or_else(|| {
            Message::new(
                "There is no plan in this drawing yet. drawplan makes one.",
                "In dieser Zeichnung gibt es noch keinen Plan. „planzeichnen“ legt einen an.",
            )
        });
        let missing = self.sets_now();
        let notes = std::iter::once(note).chain(missing.missing.values().cloned());
        Outcome {
            value: json!({ "drawings": rows, "sets": sets }),
            notes: notes.collect(),
            ..Outcome::default()
        }
    }

    /// The places that somebody took out of a dimension line of the program, on that line. Each can be put back there.
    fn dropped_from(&self, page: &Page, thing: &Thing) -> Vec<[f64; 2]> {
        let change = old_key(&page.drawing, thing).and_then(|key| page.drawing.changes.get(key));
        let view = page.sheet.views.iter().find(|view| {
            let inside = thing.key.strip_prefix(view.key.as_str());
            inside.is_some_and(|rest| rest.starts_with('/'))
        });
        let (Some(change), Some(view), Some(on)) = (change, view, thing.points.first()) else {
            return Vec::new();
        };
        let scene = page.seen.scene(&view.key, &self.history.state().model);
        let places = change.drop.iter().filter_map(|own| own.now(scene).ok());
        let places = places.map(|at| on_paper(view, at));
        let places = places.map(|at| match thing.moves {
            Moves::Right => [on.x, at.y],
            _ => [at.x, on.y],
        });
        places.collect()
    }

    pub(super) fn drawing_things(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let drawing = self.drawing_of(args)?;
        let page = self.page_now(&drawing)?;
        let wanted = args.text("find").map(|text| text.trim().to_lowercase());
        let (mut rows, mut lines) = (Vec::new(), Vec::new());
        let mut not_shown = 0_usize;
        let around = self.around(&page.seen);
        let on_sheet = OnSheet {
            drawing: &page.drawing,
            sheet: &page.sheet,
            seen: &page.seen,
            around: &around,
            numbers: &page.numbers,
        };
        for (thing, own) in page.drawn.things.iter().zip(&page.sheet.things) {
            let can_change = thing.can_move || thing.can_hide;
            let is_there = own.is_hidden || own.low != own.high;
            let is_wanted = wanted.as_ref().is_none_or(|wanted| {
                let mut texts = [&thing.key, &thing.name.en, &thing.name.de].into_iter();
                texts.any(|text| text.to_lowercase().contains(wanted))
            });
            if !(can_change && is_there && is_wanted) {
                continue;
            }
            // Of a plan that shows none each would be a line of its own.
            let is_fastener = own.kind == ThingKind::Fastener && own.is_hidden;
            if is_fastener && wanted.is_none() && drawing.leaves_out_fasteners(&own.key) {
                not_shown += 1;
                continue;
            }
            let of_hand = whole_in(&thing.key);
            let of_hand = of_hand.and_then(|id| drawing.own.iter().find(|own| own.id == id));
            let points = own.points.iter().map(|at| at.to_array());
            let is = of_hand.and_then(|own| true_size(own, &on_sheet));
            let said = is
                .is_some()
                .then(|| said_shortened(of_hand?, &on_sheet))
                .flatten();
            let values = of_hand.map(|hand| {
                let mut values = hand.to_value();
                if !own.is_hidden
                    && let Some(map) = values.as_object_mut()
                {
                    match &hand.kind {
                        Kind::Dimension(_)
                        | Kind::Angle(_)
                        | Kind::Round(_)
                        | Kind::Level(_)
                        | Kind::Area(_) => {
                            let numbers = written(&page.sheet, &thing.key);
                            if !numbers.is_empty() {
                                map.insert("numbers".to_owned(), json!(numbers));
                            }
                        }
                        Kind::Note(_) => {
                            if let Some(tip) = page.note_tips.get(&hand.id) {
                                map.insert("at".to_owned(), json!(tip.to_array()));
                            }
                        }
                        _ => {}
                    }
                }
                values
            });
            rows.push(json!({
                "key": thing.key,
                "points": points.collect::<Vec<_>>(),
                "dropped": self.dropped_from(&page, own),
                "true_sizes": is.map(|own| own.sizes()),
                "values": values,
                "name": {"en": thing.name.en, "de": thing.name.de},
                "kind": kind_key(own.kind),
                "text": own.text,
                "elements": thing.elements,
                "low": thing.low,
                "high": thing.high,
                "moved": thing.moved,
                "hidden": thing.is_hidden,
                "can_move": thing.can_move,
                "can_hide": thing.can_hide,
                "fasteners": drawing.look_of(own),
            }));
            let state = match (thing.is_hidden, thing.is_moved) {
                (true, _) => (", hidden", ", ausgeblendet"),
                (_, true) => (", moved", ", verschoben"),
                _ => ("", ""),
            };
            let name = said.as_ref().unwrap_or(&thing.name);
            lines.push(Message::new(
                format!("{}: {}{}", thing.key, name.en, state.0),
                format!("{}: {}{}", thing.key, name.de, state.1),
            ));
        }
        // What sleeps is on no sheet, and can only be thrown away by its key.
        let model = &self.history.state().model;
        let is_there = |key: &str| page.sheet.things.iter().any(|thing| thing.key == key);
        for own in drawing.own.iter().filter(|own| !is_there(&own.key())) {
            let name = own_name(own, &on_sheet);
            let key = own.key();
            let mut texts = [&key, &name.en, &name.de].into_iter();
            let is_wanted = wanted
                .as_ref()
                .is_none_or(|wanted| texts.any(|text| text.to_lowercase().contains(wanted)));
            if !is_wanted {
                continue;
            }
            lines.push(Message::new(
                format!("{key}: {}, cannot be drawn now", name.en),
                format!("{key}: {}, gerade nicht zu zeichnen", name.de),
            ));
            rows.push(json!({
                "key": key,
                "points": [],
                "values": own.to_value(),
                "name": {"en": name.en, "de": name.de},
                "text": "",
                "elements": own.parts(page.seen.scene(&own.view, model)),
                "sleeps": true,
            }));
        }
        if not_shown > 0 {
            lines.push(Message::new(
                format!("The bolts, screws and steel parts of {not_shown} {} are not shown; plancontents find=fastener lists them.", plural(not_shown, "joint", "joints")),
                format!("Die Bolzen, Schrauben und Stahlteile von {not_shown} {} sind nicht gezeigt; „planinhalt suchen=fastener“ listet sie auf.", plural(not_shown, "Verbindung", "Verbindungen")),
            ));
        }
        let (look, measured) = drawing.fasteners();
        lines.splice(0..0, self.waits_for(&drawing, &Shared::new(false)));
        let note = in_lines(&lines).unwrap_or_else(|| {
            Message::new(
                "Nothing on the plan is called like that.",
                "So heißt nichts auf dem Plan.",
            )
        });
        Ok(Outcome {
            value: json!({
                "drawing": drawing.id,
                "things": rows,
                "round": drawing.writing.step,
                "unit": drawing.writing.unit,
                "fasteners": look,
                "fasteners_measured": measured.key(),
                "sheathing": drawing.sheathing(),
                "not_shown": not_shown,
            }),
            notes: vec![note],
            ..Outcome::default()
        })
    }

    /// Puts a plan in the place of what it was, if it can be drawn, and says what is wrong with it only now.
    pub(super) fn put_drawing(
        &mut self,
        label: Message,
        old: &Arc<Drawing>,
        next: Drawing,
    ) -> Result<Outcome, CommandError> {
        let before = self.page_now(old).ok();
        self.put_drawing_over(label, old, before.as_ref(), next)
    }

    /// The same if the plan as it was is known already.
    pub(super) fn put_drawing_from(
        &mut self,
        label: Message,
        before: &Page,
        next: Drawing,
    ) -> Result<Outcome, CommandError> {
        self.put_drawing_over(label, &before.drawing, Some(before), next)
    }

    fn put_drawing_over(
        &mut self,
        label: Message,
        old: &Arc<Drawing>,
        before: Option<&Page>,
        mut next: Drawing,
    ) -> Result<Outcome, CommandError> {
        if next.changes.len() > MOST_CHANGES {
            return Err(refused(
                format!("A plan keeps {MOST_CHANGES} changes by hand at most."),
                format!("Ein Plan hält höchstens {MOST_CHANGES} Änderungen von Hand."),
            ));
        }
        if let Some(before) = before {
            self.let_hold(&mut next, before);
        }
        next.keep_to_corners(old.size(), next.size());
        if let Ok(seen) = self.seen_now(&next) {
            next.remember_sides(&seen, &self.history.state().model);
            next.know_equals(&seen, false);
        }
        self.remember_lies(&mut next);
        let before = before.map(|page| Arc::clone(&page.drawn));
        let place = (self.drawing(), next.id);
        let last = next.last_own();
        let mut next = Arc::new(next);
        let mut without_room = Vec::new();
        let notices = match self.page_now(&next) {
            Ok(page) => {
                next = self.with_numbers(&next, &page);
                let language = language_of(&page.request);
                without_room = page.sheet.all_without_room(language);
                page.drawn.notices.clone()
            }
            // It could not be drawn before either, so this change is not to blame.
            Err(error) if before.is_none() => vec![why(&error)],
            Err(error) => return Err(error),
        };
        let mut outcome = self.edit(label, None, |doc, _| {
            doc.drawings.put(next);
            Ok(())
        })?;
        let highest = self.last_things.entry(place).or_default();
        *highest = last.max(*highest);
        outcome.value = json!({ "drawing": old.id, "without_room": without_room });
        let is_known = |note: &Message| {
            let old = before.as_ref();
            old.is_some_and(|old| old.notices.contains(note))
        };
        let notices = notices.into_iter().filter(|note| !is_known(note));
        outcome.notes.extend(notices);
        Ok(outcome)
    }

    pub(super) fn drawing_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let of_plans = [
            "number",
            "view",
            "hidden",
            "round",
            "unit",
            "fasteners",
            "fasteners_measured",
            "sheathing",
            "things",
        ];
        if args.choice("sheathing") == Some("rows") && !old.can_show_rows() {
            return Err(no_rows());
        }
        if of_plans.iter().any(|name| args.given(name)) {
            refuse_on_part(&old)?;
        }
        let mut next = Drawing::clone(&old);
        if let Some(name) = args.text("name") {
            next.name = one_line(name);
            // The title block has it as well from now on.
            next.title = None;
            if next.name.is_empty() {
                return Err(bad(
                    "name",
                    "a plan needs a name",
                    "Ein Plan braucht einen Namen",
                ));
            }
        }
        if let Some(number) = args.text("number") {
            next.number = Some(one_line(number)).filter(|number| !number.is_empty());
        }
        if let Some(language) = args.choice("language") {
            next.say("german", language == "de");
        }
        if let Some(hidden) = args.flag("hidden") {
            next.say("hidden", hidden);
        }
        take_writing(args, &mut next.writing)?;
        if let Some(value) = args.choice("sheathing") {
            next.set_sheathing(value);
        }
        if let Some(measured) = fasteners::measured(args) {
            next.say_of_fasteners("measured", measured);
        }
        let look = Look::of(args);
        let mut said = Vec::new();
        if args.given("things") {
            let look = look.ok_or_else(|| {
                bad(
                    "things",
                    "say with `fasteners` how these are to be shown",
                    "Mit „fasteners“ angeben, wie sie gezeigt werden sollen",
                )
            })?;
            said.push(self.show_fasteners(args, &mut next, look)?);
        } else if let (Some(look), None) = (look, args.text("view")) {
            next.say_of_fasteners("look", look);
        }
        let scale = args.number("scale");
        // The program is to choose the scale again.
        let is_free = scale == Some(0.0) && !args.given("view");
        let scale = scale.filter(|_| !is_free);
        if scale.is_some_and(|scale| !SCALES.contains(&scale)) {
            return Err(wrong_scale());
        }
        let paper = args.choice("paper").and_then(paper_named);
        let lies = args.choice("orientation");
        let anew = args.flag("arrange") == Some(true) || is_free;
        let mut is_laid_out = false;
        if let Some(view) = args.text("view") {
            let look = look.filter(|_| !args.given("things"));
            if scale.is_none() && look.is_none() {
                return Err(bad(
                    "view",
                    "a view is named together with its scale or with what becomes of its fasteners",
                    "Eine Ansicht wird zusammen mit ihrem Maßstab oder mit der Darstellung ihrer Verbindungsmittel genannt",
                ));
            }
            if anew || paper.is_some() || lies.is_some() {
                return Err(bad(
                    "view",
                    "with a view only its scale and its fasteners change; give paper and layout by themselves",
                    "Mit einer Ansicht ändern sich nur ihr Maßstab und ihre Verbindungsmittel; Papier und Anordnung gesondert angeben",
                ));
            }
            let page = self.page_now(&old)?;
            let key = named_view(&page, view)?;
            next.settle(&page.sheet);
            if let Some(scale) = scale {
                next.scale_view(&page.sheet, &key, scale);
            }
            if let (Some(look), Some(view)) = (look, next.view_mut(&key)) {
                view.fasteners = Some(look);
            }
        } else if anew || scale.is_some() || paper.is_some() || lies.is_some() {
            is_laid_out = true;
            if anew {
                self.stand_anew(&mut next)?;
            }
            let lies = match lies {
                Some("landscape") => Orientation::Landscape,
                Some("upright") => Orientation::Upright,
                Some(_) => Orientation::Auto,
                None => old.orientation(),
            };
            next.scale_by_hand = (next.scale_by_hand && !is_free) || scale.is_some();
            let paper = paper.unwrap_or(old.paper());
            said.extend(self.lay_out(&mut next, (paper, lies), scale, anew)?);
        }
        let label = Message::new("Set up plan", "Plan einrichten");
        let before = self.named_scale(&old);
        let mut outcome = self.put_drawing(label, &old, next)?;
        let now = self.history.state().drawings.get(old.id).cloned();
        if let Some(now) = now.filter(|_| is_laid_out) {
            let named = self.named_scale(&now);
            let words = |language| scale_words(named, language);
            let (en, de) = (words(Language::English), words(Language::German));
            match scale {
                None if named != before => said.push(Message::new(
                    format!("The scale is {en} now."),
                    format!("Der Maßstab ist jetzt {de}."),
                )),
                Some(given) if named != given => {
                    let words = |language| scale_words(given, language);
                    let given = (words(Language::English), words(Language::German));
                    said.push(Message::new(
                        format!("The views keep the scales that were given to them, and the title block names {en}. {} is for views that are added.", given.0),
                        format!("Die Ansichten behalten ihre eigenen Maßstäbe, und das Schriftfeld nennt {de}. {} gilt für Ansichten, die dazukommen.", given.1),
                    ));
                }
                _ => {}
            }
        }
        outcome.notes.extend(said);
        Ok(outcome)
    }

    /// Shows the fasteners of single joints in another way and says which these are.
    fn show_fasteners(
        &mut self,
        args: &Args,
        next: &mut Drawing,
        look: Look,
    ) -> Result<Message, CommandError> {
        let (old, page, picked) = self.picked_things(args)?;
        let things = page.sheet.things.iter();
        let things: BTreeMap<&str, &Thing> = things.map(|own| (own.key.as_str(), own)).collect();
        let mut joints = BTreeSet::new();
        for at in picked {
            let Some(thing) = page.sheet.things.get(at) else {
                continue;
            };
            let meant = fasteners::meant_by(thing);
            if meant.is_empty() {
                return Err(CommandError::Refused(fasteners::not_one()));
            }
            for key in meant {
                joints.insert(key.clone());
                let Some(thing) = things.get(key.as_str()) else {
                    continue;
                };
                next.change(
                    (&page.sheet.things, thing),
                    old_key(&old, thing),
                    |change| {
                        change.hidden = look == Look::None;
                        change.fasteners = Some(look).filter(|look| *look != Look::None);
                    },
                );
            }
        }
        Ok(fasteners::said_of(&joints, &page.seen))
    }

    /// Gives a plan another paper or scale. Views that somebody placed keep their places on it as far as that makes sense.
    /// Says which views could not stay in line. A scale that somebody gave stays.
    pub(super) fn lay_out(
        &mut self,
        next: &mut Drawing,
        (paper, lies): (Paper, Orientation),
        scale: Option<f64>,
        anew: bool,
    ) -> Result<Option<Message>, CommandError> {
        let scale = scale.or_else(|| next.scale_by_hand.then_some(next.scale));
        let request = self.drawing_request(next)?;
        let seen = self.seen_now(next)?;
        paper_key(paper).clone_into(&mut next.paper);
        let settings = frato_drawing::SheetSettings {
            orientation: lies,
            ..self.drawing_settings(next, &request)
        };
        // Also those that have no place yet, but none that was taken away.
        let views = seen.views().into_iter().filter_map(|(key, _)| {
            let view = next.view(&key);
            let own = view.filter(|view| view.keeps_scale());
            let is_away = view.is_some_and(|view| view.away);
            (!is_away).then(|| (key, own.and_then(|view| view.scale)))
        });
        let views: Vec<(String, Option<f64>)> = views.collect();
        if views.is_empty() {
            // Nothing is there to be laid out, and every view keeps its place for the day it shows something.
            next.upright = match lies {
                Orientation::Auto => next.upright,
                lies => lies == Orientation::Upright,
            };
            next.scale = scale.unwrap_or(next.scale);
            return Ok(None);
        }
        let held = next.held(&seen.stands());
        let says = self.says_of(next);
        let sheet = seen.with(|whole| match scale {
            // Laid out anew without a scale, it gets the largest one that has room.
            None if anew => says.on(whole).only(&views).on(&settings),
            scale => (says.on(whole).only(&views)).at_scale(&settings, scale.unwrap_or(next.scale)),
        });
        let sheet = sheet.map_err(|error| undrawn(&error))?;
        let is_by_hand = next.views.iter().any(|view| view.by_hand);
        if anew || !is_by_hand {
            // At its own choice the program takes a smaller scale rather than views out of line.
            let smaller = smaller_scales(sheet.scale).into_iter().skip(1).take(2);
            let smaller = smaller.filter(|_| scale.is_none()).filter_map(|scale| {
                let drawn = seen.with(|whole| {
                    let whole = says.on(whole).only(&views);
                    whole.at_scale(&settings, scale)
                });
                drawn.ok()
            });
            let lost = lost_lines(&sheet, &settings, next, &held);
            let lined = std::iter::once(sheet.clone())
                .chain(smaller)
                .filter(|_| !lost.is_empty())
                .find_map(|sheet| {
                    let places = lined_up(&sheet, &settings, next, &held)?;
                    Some((sheet, places))
                });
            let (sheet, places) =
                lined.map_or((sheet, None), |(sheet, places)| (sheet, Some(places)));
            let lost = if places.is_some() { Vec::new() } else { lost };
            next.lay_out_as(&sheet, paper, scale);
            next.stand_at(places.unwrap_or_default(), &held, &lost);
            next.know_views(&seen);
            next.know_equals(&seen, true);
            return Ok(said_lost(next, &lost));
        }
        let page = self.page_of_size(next)?;
        let wanted = scale.unwrap_or(next.scale);
        let ratio = wanted / next.scale;
        let stretch = sheet.size / page.size;
        // A part has its breaks at other places then, and its sides another length on the paper.
        let is_part = next.part_shown().is_some();
        next.lie_as_part(&sheet);
        for view in &mut next.views {
            let shown = page.views.iter().find(|own| own.key == view.id);
            // A scale of its own that nobody gave goes with that of the plan.
            let own = view.scale.filter(|_| !view.by_hand);
            view.scale = own.map_or(view.scale, |own| {
                Some((own * ratio).max(*SCALES.start()).min(*SCALES.end()))
            });
            let Some(shown) = shown else { continue };
            let size = (shown.high - shown.low) * shown.scale;
            let mut size = size / view.scale.unwrap_or(wanted);
            if is_part {
                let now = sheet.views.iter().find(|own| own.key == view.id);
                size = now.map_or(size, |now| now.high - now.low);
            }
            let middle = (shown.low + shown.high) / 2.0 * stretch;
            let at = middle - size / 2.0;
            view.at = at.to_array();
        }
        next.scale = wanted;
        next.foot = sheet.foot;
        next.upright = sheet.size.y > sheet.size.x;
        Ok(None)
    }

    /// The sheet of a plan as it is in the document.
    fn page_of_size(&mut self, next: &Drawing) -> Result<Arc<Sheet>, CommandError> {
        let old = self.history.state().drawings.get(next.id).cloned();
        let old = old.unwrap_or_else(|| Arc::new(next.clone()));
        Ok(self.page_now(&old)?.sheet)
    }

    pub(super) fn drawing_copy(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.need_room(1, 0)?;
        let old = self.drawing_of(args)?;
        let name = args.text("name").map(one_line);
        let name = name.filter(|name| !name.is_empty());
        let copy = Drawing {
            // As after a rename the title block has the new name as well.
            title: old.title.clone().filter(|_| name.is_none()),
            name: self.free_name(&name.unwrap_or_else(|| old.name.clone())),
            printed: None,
            printed_parts: BTreeMap::new(),
            ..Drawing::clone(&old)
        };
        let said = copy.name.clone();
        let label = Message::new("Copy plan", "Plan kopieren");
        self.add_drawings(label, |doc, outcome| {
            let id = doc.drawings.add(copy);
            outcome.value = with_ids(&[id]);
            outcome.notes.push(Message::new(
                format!("Plan {id} “{said}” made."),
                format!("Plan {id} „{said}“ angelegt."),
            ));
        })
    }

    pub(super) fn drawing_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let label = Message::new("Throw plan away", "Plan verwerfen");
        self.edit(label, None, |doc, outcome| {
            doc.drawings.remove(old.id);
            outcome.value = json!({ "drawing": old.id });
            outcome.notes.push(Message::new(
                format!("The plan “{}” is no longer in the drawing.", old.name),
                format!("Der Plan „{}“ ist nicht mehr in der Zeichnung.", old.name),
            ));
            Ok(())
        })
    }

    /// The plans that are to be printed, each once.
    fn drawings_to_print(&self, args: &Args) -> Result<Vec<Arc<Drawing>>, CommandError> {
        let all = &self.history.state().drawings;
        let is_all = args.flag("all") == Some(true);
        let keys = args.keys("drawings").unwrap_or_default();
        if let Some(set) = args.text("set").filter(|own| !own.trim().is_empty()) {
            if is_all || !keys.is_empty() || args.count("drawing").is_some() {
                return Err(bad(
                    "set",
                    "give either `set`, or `drawing`, `drawings` or `all`",
                    "Entweder „set“ angeben, oder „drawing“, „drawings“ oder „all“",
                ));
            }
            let plans = self.set_called(set)?.plans;
            return Ok(plans
                .iter()
                .filter_map(|id| all.get(*id).cloned())
                .collect());
        }
        let mut wanted: Vec<Arc<Drawing>> = Vec::new();
        if args.count("drawing").is_some() || (keys.is_empty() && !is_all) {
            wanted.push(self.drawing_of(args)?);
        }
        for key in keys {
            let own = key.parse::<u64>().ok().and_then(|id| all.get(id));
            wanted.push(own.cloned().ok_or_else(|| {
                let list = self.numbered_drawings();
                bad(
                    "drawings",
                    format!("there is no plan {key}; there are {list}"),
                    format!("Es gibt keinen Plan {key}; es gibt {list}"),
                )
            })?);
        }
        if is_all {
            return Ok(all.iter().cloned().collect());
        }
        let mut known = BTreeSet::new();
        wanted.retain(|own| known.insert(own.id));
        Ok(wanted)
    }

    pub(super) fn drawing_print(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let format = Format::of(&path)?;
        let wanted = self.drawings_to_print(args)?;
        let (mut pages, mut notes, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        let (asleep, wanted): (Vec<_>, Vec<_>) =
            wanted.into_iter().partition(|own| self.is_asleep(own.id));
        notes.extend(asleep.iter().map(|own| said_asleep(&own.name)));
        if let (true, Some(why)) = (wanted.is_empty(), notes.first()) {
            return Err(CommandError::Refused(why.clone()));
        }
        let shared = Shared::new(false);
        for drawing in wanted {
            // The empty sheet that stands for it in the window is nothing to print.
            if let Some(why) = self.waits_for(&drawing, &shared) {
                failed.push((drawing.name.clone(), why));
                continue;
            }
            let page = self.page_now(&drawing).and_then(|page| {
                let input = page.seen.input();
                let lists = lists_behind(&page.request, input, &page.sheet, &page.settings);
                let lists = lists.map_err(|error| undrawn(&error))?;
                Ok((page, lists))
            });
            match page {
                Ok(page) => pages.push(page),
                Err(error) => failed.push((drawing.name.clone(), why(&error))),
            }
        }
        if let (true, Some((name, why))) = (pages.is_empty(), failed.first()) {
            return Err(refused(
                format!("The plan “{name}” cannot be drawn: {}", why.en),
                format!("Der Plan „{name}“ lässt sich nicht zeichnen: {}", why.de),
            ));
        }
        let mut labelled: Vec<(String, &Sheet)> = Vec::new();
        for (at, (page, lists)) in (1..).zip(&pages) {
            let word = if page.request.german { "liste" } else { "list" };
            labelled.push((at.to_string(), &page.sheet));
            let lists = (1..).zip(lists);
            labelled.extend(lists.map(|(own, list)| (format!("{at}-{word}-{own}"), list)));
        }
        let files = write_sheets(&path, format, &labelled)?;
        let is_one = pages.len() == 1 && failed.is_empty();
        // What there is to say about several plans is said once, with the names of all. The plans of a permit show one
        // house, so many of them have the same to say.
        let mut remarks: Vec<(Vec<&str>, &Message)> = Vec::new();
        for (page, _) in &pages {
            for note in &page.drawn.notices {
                // What the set lacks is said of none of them.
                let is_bare = is_one || page.says.missing.as_ref() == Some(note);
                let name = (!is_bare).then_some(page.drawing.name.as_str());
                match remarks.iter_mut().find(|(_, own)| *own == note) {
                    Some((names, _)) => names.extend(name),
                    None => remarks.push((name.into_iter().collect(), note)),
                }
            }
        }
        notes.extend(remarks.into_iter().map(|(names, note)| {
            if names.is_empty() {
                return note.clone();
            }
            let names: Vec<String> = names.into_iter().map(str::to_owned).collect();
            Message::new(
                format!(
                    "{}: {}",
                    named_first(names.clone(), Language::English),
                    note.en
                ),
                format!("{}: {}", named_first(names, Language::German), note.de),
            )
        }));
        let printed = pages.iter().map(|(page, _)| page.drawing.as_ref());
        notes.extend(self.heights_of_sets(printed));
        notes.extend(failed.iter().map(|(name, why)| {
            Message::new(
                format!("The plan “{name}” could not be drawn: {}", why.en),
                format!("Der Plan „{name}“ ließ sich nicht zeichnen: {}", why.de),
            )
        }));
        let set = args.text("set").and_then(|set| self.set_called(set).ok());
        notes.extend(set.and_then(|set| self.parts_missing(&set)));
        notes.extend(files_note(&files));
        let mut pictures = pages.iter().flat_map(|(page, _)| &page.sheet.pictures);
        if matches!(format, Format::Dxf) && pictures.any(|own| own.thing.is_some()) {
            notes.push(Message::new(
                "DXF files hold no pictures: a frame stands in the place of each. PDF and SVG have them.",
                "DXF-Dateien enthalten keine Bilder: An ihrer Stelle steht ein Rahmen. In PDF und SVG sind sie da.",
            ));
        }
        let cut = pages.iter();
        let cut = cut.map(|(page, _)| (page.sheet.as_ref(), page.drawing.name.clone()));
        notes.extend(block_note(cut));
        let listed: Vec<Value> = pages
            .iter()
            .map(|(page, lists)| {
                json!({
                    "drawing": page.drawing.id,
                    "name": page.drawing.name,
                    "number": page.says.number().unwrap_or(&page.request.number),
                    "scale": page.sheet.scale,
                    "omitted": page.sheet.omitted,
                    "without_room": page.sheet.all_without_room(language_of(&page.request)),
                    "list_sheets": lists.len(),
                    "fingerprint": page.sheet.fingerprint,
                })
            })
            .collect();
        let label = Message::new("Print plans", "Pläne drucken");
        let mut outcome = self.edit(label, None, |doc, _| {
            for (page, _) in &pages {
                let mut print = page.seen.print(page.drawing.head_state().as_ref());
                print.whole = doc.stamp(&print.whole, false);
                crate::exports::mark(crate::exports::Mark::Drawing(
                    page.drawing.id,
                    print.whole.clone(),
                    page.drawing.layout_stamp(doc.project.north),
                ));
                // It is a print of that part number as well.
                let equals = page.seen.equals().filter(|own| !own.is_mixed);
                if let Some(number) = equals.and_then(|own| own.number) {
                    doc.printed.insert(number, print.whole.clone());
                    doc.printed_in.insert(number, language_of(&page.request));
                }
                doc.drawings.put(Arc::new(Drawing {
                    printed: Some(print.whole),
                    printed_parts: print.parts,
                    ..Drawing::clone(&page.drawing)
                }));
            }
            Ok(())
        })?;
        outcome.value = json!({
            "files": files.iter().map(|file| file.to_string_lossy()).collect::<Vec<_>>(),
            "plans": listed,
        });
        let missing = asleep
            .iter()
            .map(|plan| plan.name.clone())
            .chain(failed.into_iter().map(|(name, _)| name));
        crate::exports::missing_plans(&mut outcome, missing);
        outcome.notes.extend(notes);
        Ok(outcome)
    }

    // ---- by hand ----

    /// The things of a plan with these keys, by their places on the sheet.
    fn picked_things(
        &mut self,
        args: &Args,
    ) -> Result<(Arc<Drawing>, Page, BTreeSet<usize>), CommandError> {
        let drawing = self.drawing_of(args)?;
        let page = self.page_now(&drawing)?;
        let mut picked = BTreeSet::new();
        for key in with_members(&drawing, need(args.keys("things"), "things")?)? {
            picked.insert(find(&page.sheet, &key).ok_or_else(|| unknown_key(&key))?);
        }
        Ok((drawing, page, picked))
    }

    fn names(&self, page: &Page, things: &[usize]) -> (String, String) {
        let model = &self.history.state().model;
        let things = things.iter().filter_map(|at| page.sheet.things.get(*at));
        let names: Vec<Message> = things
            .map(|thing| thing_name(thing, &page.sheet, model))
            .collect();
        listed(&names)
    }

    pub(super) fn drawing_move(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let [right, up] = ["right", "up"].map(|name| args.number(name).unwrap_or(0.0));
        let by = DVec2::new(right, up);
        if by == DVec2::ZERO {
            return Err(bad(
                "right",
                "say how far to the right or up, in millimetres on the paper; negative numbers go left and down",
                "Wie weit nach rechts oder oben, in Millimetern auf dem Papier; negative Zahlen gehen nach links und unten",
            ));
        }
        let (old, page, picked) = self.picked_things(args)?;
        let mut next = Drawing::clone(&old);
        next.settle(&page.sheet);
        let mut views = Vec::new();
        let held = old.held(&page.seen.stands());
        let (mut moved, mut loose) = (0usize, Vec::new());
        let (mut fixed, mut across, mut aside) = (Vec::new(), Vec::new(), Vec::new());
        for at in &picked {
            let Some(thing) = page.sheet.things.get(*at) else {
                continue;
            };
            // It goes along with what it belongs to.
            if is_within(&page.sheet.things, thing, &picked) {
                continue;
            }
            if thing.kind == ThingKind::View {
                if args.flag("in_line") == Some(false) {
                    let is_it = |key: &String| *key == thing.key;
                    let is_held = held.iter().any(|own| is_it(&own.0) || is_it(&own.2));
                    loose.extend(is_held.then_some(*at));
                    next.untie(&thing.key);
                }
                views.push(thing.key.as_str());
                moved += 1;
                continue;
            }
            let own = thing.moves.along(by);
            if let Some(id) = whole_in(&thing.key) {
                if self.move_own(&mut next, &page, id, by) {
                    moved += 1;
                } else if thing.moves == Moves::Freely {
                    aside.push(*at);
                } else {
                    across.push(*at);
                }
                continue;
            }
            if own == DVec2::ZERO {
                let list = if thing.moves == Moves::Not {
                    &mut fixed
                } else {
                    &mut across
                };
                list.push(*at);
                continue;
            }
            let known = next.changes_of(thing, old_key(&old, thing)).into_iter();
            let mut known = known.filter_map(|key| Some(next.moved(key, next.changes.get(key)?)));
            let to = farther(known.find(|by| *by != DVec2::ZERO).unwrap_or_default(), own)?;
            let to = to * old.measure_of(&thing.key, thing.room.as_ref());
            next.change(
                (&page.sheet.things, thing),
                old_key(&old, thing),
                |change| change.by = to.to_array(),
            );
            moved += 1;
        }
        next.shift_views(&views, by, &page.seen.stands())?;
        let said = [
            self.said_fixed(&page, &fixed),
            self.said_across(&page, &across),
            self.said_aside(&page, &aside),
        ];
        let mut said = said.into_iter().flatten();
        if moved == 0 {
            let why = said.next();
            return Err(CommandError::Refused(why.unwrap_or_else(|| {
                Message::new("Nothing was moved.", "Es wurde nichts verschoben.")
            })));
        }
        let label = Message::new("Move on the plan", "Im Plan verschieben");
        let mut outcome = self.put_drawing(label, &old, next)?;
        outcome.notes.extend(said);
        if !loose.is_empty() {
            let (en, de) = self.names(&page, &loose);
            outcome.notes.push(Message::new(
                format!("No longer in line with other views: {en}."),
                format!("Nicht mehr in der Flucht mit anderen Ansichten: {de}."),
            ));
        }
        Ok(outcome)
    }

    fn said_fixed(&self, page: &Page, things: &[usize]) -> Option<Message> {
        let (en, de) = self.names(page, things);
        (!things.is_empty()).then(|| {
            Message::new(
                format!("This has its fixed place: {en}. The whole view can be moved."),
                format!(
                    "Das hat seinen festen Platz: {de}. Die ganze Ansicht lässt sich verschieben."
                ),
            )
        })
    }

    fn said_aside(&self, page: &Page, things: &[usize]) -> Option<Message> {
        let (en, de) = self.names(page, things);
        (!things.is_empty()).then(|| {
            Message::new(
                format!("This moves only to and from what it measures: {en}."),
                format!("Das lässt sich nur auf das Gemessene zu oder davon weg schieben: {de}."),
            )
        })
    }

    fn said_across(&self, page: &Page, things: &[usize]) -> Option<Message> {
        let first = page.sheet.things.get(*things.first()?)?;
        let (en, de) = self.names(page, things);
        Some(if first.moves == Moves::Up {
            Message::new(
                format!("This moves only up and down: {en}."),
                format!("Das lässt sich nur nach oben und unten verschieben: {de}."),
            )
        } else {
            Message::new(
                format!("This moves only to the left and right: {en}."),
                format!("Das lässt sich nur nach links und rechts verschieben: {de}."),
            )
        })
    }

    pub(super) fn drawing_hide(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let (old, page, picked) = self.picked_things(args)?;
        let mut next = Drawing::clone(&old);
        let (mut hidden, mut fixed) = (0usize, Vec::new());
        for at in &picked {
            let Some(thing) = page.sheet.things.get(*at) else {
                continue;
            };
            if !thing.kind.can_hide() {
                fixed.push(*at);
                continue;
            }
            next.change(
                (&page.sheet.things, thing),
                old_key(&old, thing),
                |change| change.hidden = true,
            );
            hidden += 1;
        }
        let (en, de) = self.names(&page, &fixed);
        let said = Message::new(
            format!("This cannot be hidden: {en}."),
            format!("Das lässt sich nicht ausblenden: {de}."),
        );
        if hidden == 0 {
            return Err(CommandError::Refused(said));
        }
        let label = Message::new("Hide on the plan", "Im Plan ausblenden");
        let mut outcome = self.put_drawing(label, &old, next)?;
        outcome.notes.extend((!fixed.is_empty()).then_some(said));
        Ok(outcome)
    }

    pub(super) fn drawing_show(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let label = Message::new("Show on the plan", "Im Plan zeigen");
        if args.keys("things").is_none() {
            let old = self.drawing_of(args)?;
            let mut next = Drawing::clone(&old);
            next.show_all();
            if next == *old {
                return Err(refused(
                    "Nothing is hidden on this plan.",
                    "Auf diesem Plan ist nichts ausgeblendet.",
                ));
            }
            return self.put_drawing(label, &old, next);
        }
        let (old, page, picked) = self.picked_things(args)?;
        let mut next = Drawing::clone(&old);
        let mut along = Vec::new();
        for at in &picked {
            let Some(thing) = page.sheet.things.get(*at) else {
                continue;
            };
            let key = old_key(&old, thing);
            let mut own = old.changes_of(thing, key).into_iter();
            let is_own = own.any(|key| old.changes.get(key).is_some_and(|own| own.hidden));
            if is_own {
                next.change((&page.sheet.things, thing), key, |change| {
                    change.hidden = false
                });
            }
            let is_left_out = old.leaves_out_fasteners(&thing.key);
            if thing.kind == ThingKind::Fastener && thing.is_hidden && is_left_out {
                next.change((&page.sheet.things, thing), key, |change| {
                    change.fasteners.get_or_insert(Look::Symbol);
                });
                continue;
            }
            // It stays out of sight as long as what it belongs to does.
            along.extend(hidden_over(&page.sheet.things, thing, &picked));
        }
        let said = (!along.is_empty()).then(|| {
            along.sort_unstable();
            along.dedup();
            let (en, de) = self.names(&page, &along);
            Message::new(
                format!("It belongs to something that is hidden itself: {en}."),
                format!("Es gehört zu etwas, das selbst ausgeblendet ist: {de}."),
            )
        });
        if next == *old {
            let why = said.unwrap_or_else(|| {
                Message::new("This is not hidden.", "Das ist nicht ausgeblendet.")
            });
            return Err(CommandError::Refused(why));
        }
        let mut outcome = self.put_drawing(label, &old, next)?;
        outcome.notes.extend(said);
        Ok(outcome)
    }

    pub(super) fn drawing_reset(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let is_all = args.flag("all") == Some(true);
        let is_lost = args.flag("lost") == Some(true);
        let Some(keys) = args.keys("things") else {
            return self.reset_all(&old, is_all, is_lost);
        };
        if is_all || is_lost {
            return Err(bad(
                "things",
                "give either `things`, or `all` or `lost`",
                "Entweder „things“ angeben, oder „alles“ oder „verlorene“",
            ));
        }
        let mut next = Drawing::clone(&old);
        let page = self.page_now(&old)?;
        let mut views = Vec::new();
        for key in &with_members(&old, keys)? {
            let thing = find(&page.sheet, key).and_then(|at| page.sheet.things.get(at));
            let known = thing.and_then(|thing| old_key(&old, thing));
            // Also what sleeps can be dropped.
            let known =
                known.or_else(|| old.changes.get_key_value(key).map(|(key, _)| key.as_str()));
            let view = old.view(key).filter(|view| view.by_hand);
            if thing.is_none() && known.is_none() && view.is_none() {
                return Err(unknown_key(key));
            }
            if let Some(thing) = thing.filter(|own| is_row(own)) {
                next.change((&page.sheet.things, thing), None, |own| {
                    *own = Change::default()
                });
            } else if let Some(known) = known {
                next.changes.remove(known);
            }
            views.extend(view);
            if let Some(view) = next.view_mut(key) {
                view.fasteners = None;
            }
        }
        if !views.is_empty() {
            let mut fresh = Drawing::clone(&old);
            for view in &views {
                if let Some(own) = fresh.view_mut(&view.id).filter(|own| !own.is_detail()) {
                    own.by_hand = false;
                }
            }
            self.lay_out_anew(&mut fresh, (old.paper(), old.orientation()))?;
            for view in views {
                if !is_drawn(Some(&page.sheet), &view.id) {
                    next.forget_place(&view.id);
                    continue;
                }
                let own = fresh.view(&view.id).cloned();
                if let Some((own, place)) = own.zip(next.view_mut(&view.id)) {
                    *place = Placed {
                        fasteners: None,
                        ..own
                    };
                }
            }
        }
        if next == *old {
            return Err(nothing_by_hand());
        }
        let count = old.count_by_hand().saturating_sub(next.count_by_hand());
        self.put_back(&old, next, said_back(count))
    }

    /// Takes everything back, or drops what sleeps. Without a word which of both it asks: nobody loses the work of an hour
    /// for a word too few.
    fn reset_all(
        &mut self,
        old: &Arc<Drawing>,
        is_all: bool,
        is_lost: bool,
    ) -> Result<Outcome, CommandError> {
        let count = old.count_by_hand();
        if count == 0 {
            return Err(nothing_by_hand());
        }
        let mut next = Drawing::clone(old);
        if is_all {
            next.changes.clear();
            for view in &mut next.views {
                view.fasteners = None;
            }
            if next.views.iter().any(|view| view.by_hand) {
                for view in next.views.iter_mut().filter(|view| !view.is_detail()) {
                    view.by_hand = false;
                }
                let page = self.page_now(old).ok();
                let laid = self.lay_out_anew(&mut next, (old.paper(), old.orientation()));
                if page.is_some() {
                    laid?;
                }
                let sheet = page.as_ref().map(|page| page.sheet.as_ref());
                for view in old.views.iter().filter(|view| view.by_hand) {
                    if !is_drawn(sheet, &view.id) {
                        next.forget_place(&view.id);
                    }
                }
            }
            return self.put_back(old, next, said_back(count));
        }
        let page = self.page_now(old)?;
        if !is_lost {
            return Err(CommandError::Refused(self.said_which(&page, old)));
        }
        let asleep: BTreeSet<usize> = page.sheet.asleep.iter().copied().collect();
        if asleep.is_empty() {
            return Err(refused(
                "Every change on this plan has what it belongs to.",
                "Auf diesem Plan findet jede Änderung, wozu sie gehört.",
            ));
        }
        let mut at = 0..;
        next.changes
            .retain(|_, _| at.next().is_none_or(|at| !asleep.contains(&at)));
        let count = asleep.len();
        let said = Message::new(
            format!(
                "{count} {} dropped that had nothing to go with any more.",
                plural(count, "change", "changes")
            ),
            format!(
                "{count} {} verworfen, die nichts mehr {}, wozu sie {}.",
                plural(count, "Änderung", "Änderungen"),
                plural(count, "fand", "fanden"),
                plural(count, "gehört", "gehören"),
            ),
        );
        self.put_back(old, next, said)
    }

    /// Puts the plan without some changes in its place, and first says which are gone.
    fn put_back(
        &mut self,
        old: &Arc<Drawing>,
        next: Drawing,
        said: Message,
    ) -> Result<Outcome, CommandError> {
        let label = Message::new(
            "Take changes on the plan back",
            "Änderungen im Plan zurücknehmen",
        );
        let mut outcome = self.put_drawing(label, old, next)?;
        outcome.notes.insert(0, said);
        Ok(outcome)
    }

    /// Asks which changes shall go, and names them.
    fn said_which(&self, page: &Page, drawing: &Drawing) -> Message {
        let things = page.sheet.things.iter().enumerate();
        let changed = things.filter(|(_, thing)| {
            let is_chosen = |view: &Placed| view.by_hand || view.fasteners.is_some();
            let is_placed = || drawing.view(&thing.key).is_some_and(is_chosen);
            thing.change.is_some() || thing.kind == ThingKind::View && is_placed()
        });
        let changed: Vec<usize> = changed.map(|(at, _)| at).collect();
        let (en, de) = self.names(page, &changed);
        let (count, lost) = (drawing.count_by_hand(), page.sheet.asleep.len());
        let mut said = Message::new(
            format!(
                "{count} {} by hand on this plan{}{en}. Name {} with `things`; resetinplan all=yes takes everything back",
                plural(count, "change", "changes"),
                if changed.is_empty() { "" } else { ": " },
                plural(count, "it", "them"),
            ),
            format!(
                "Auf diesem Plan {} {count} {} von Hand{}{de}. Mit „things“ einzeln nennen; „implanzurück alles=ja“ nimmt alles zurück",
                plural(count, "ist", "sind"),
                plural(count, "Änderung", "Änderungen"),
                if changed.is_empty() { "" } else { ": " },
            ),
        );
        if lost > 0 {
            said.en += &format!(
                ", resetinplan lost=yes only the {lost} that {} nothing to go with any more",
                plural(lost, "has", "have")
            );
            said.de += &format!(
                ", „implanzurück verlorene=ja“ nur die {lost}, die nichts mehr {}, wozu sie {}",
                plural(lost, "findet", "finden"),
                plural(lost, "gehört", "gehören")
            );
        }
        said.en.push('.');
        said.de.push('.');
        said
    }

    /// Laid out anew, a plan stands on what is there now if nothing is left of what it stood on.
    pub(super) fn stand_anew(&self, next: &mut Drawing) -> Result<(), CommandError> {
        for view in &mut next.views {
            // Who lays the views out anew has seen from where they look.
            view.seen_from = None;
        }
        // Of what all parts are gone nothing is left to stand on, and that is no reason to change nothing.
        let first = self.stands_anew(&self.drawing_request(next)?);
        if let Some(stands) = first.ok().flatten() {
            next.stand_on(1, &stands);
        }
        let model = &self.history.state().model;
        for source in next.shown_sources() {
            let request = next.request_from(source, model);
            // The parts of this one may all be gone.
            let stands = request.and_then(|own| self.stands_anew(&own).ok().flatten());
            if let Some(stands) = stands {
                next.stand_on(source, &stands);
            }
        }
        Ok(())
    }

    /// Lays the views out as the program would, at the scale the plan has.
    fn lay_out_anew(
        &mut self,
        next: &mut Drawing,
        lies: (Paper, Orientation),
    ) -> Result<Option<Message>, CommandError> {
        // A part that became longer may have no room at the old one.
        let is_part = next.part_shown().is_some();
        let scale = (!is_part || next.scale_by_hand).then_some(next.scale);
        self.lay_out(next, lies, scale, true)
    }
}

impl Drawing {
    /// Remembers from where the views see their timber that have not been looked at yet.
    fn remember_sides(&mut self, seen: &Seen, model: &Model) {
        let stands = seen.stands();
        // Those of a permit go by how the house lies.
        let of_permit: BTreeSet<u64> = self.permits().map(|(source, _)| source).collect();
        for view in &mut self.views {
            if view.piece.is_some() || view.cut.is_some() {
                view.seen_from = None;
            } else if view.seen_from.is_none()
                && !view.away
                && !of_permit.contains(&source_of(&view.id).0)
            {
                let stand = stands.iter().find(|own| own.key == view.id);
                view.seen_from = stand.and_then(|own| seen_from(seen, own, model));
            }
        }
    }

    /// Gives one view a scale of its own. Its middle stays where it is.
    pub(super) fn scale_view(&mut self, sheet: &Sheet, key: &str, scale: f64) {
        let shown = sheet.views.iter().find(|view| view.key == key);
        self.settle(sheet);
        let of_plan = self.scale;
        let old = self.view(key).and_then(|view| view.scale);
        if scale != old.unwrap_or(of_plan) {
            self.untie(key);
        }
        if let Some(view) = self.view_mut(key) {
            if let Some(shown) = shown {
                let size = (shown.high - shown.low) * shown.scale / scale;
                view.at = ((shown.low + shown.high - size) / 2.0).to_array();
            }
            let is_own = view.is_detail() || scale != of_plan;
            view.scale = is_own.then_some(scale);
            view.by_hand = true;
        }
    }

    /// Puts views at other places than their sheet had them, and in these lines but for those that were lost.
    fn stand_at(
        &mut self,
        places: BTreeMap<String, DVec2>,
        held: &[(String, Line, String)],
        lost: &[(String, Line, String)],
    ) {
        for (key, at) in places {
            if let Some(view) = self.view_mut(&key) {
                view.at = at.to_array();
            }
        }
        for own in held.iter().filter(|own| !lost.contains(own)) {
            let (key, line, other) = own;
            // The sheet may have them in line the other way round already.
            if self.is_behind(other, key, *line) {
                continue;
            }
            if let Some(view) = self.view_mut(key) {
                view.follow(*line, Some(other.clone()));
            }
        }
    }

    /// Whether the parts are those that it was printed with, whatever became of the views.
    fn has_parts_of(&self, now: &SeenPrint) -> bool {
        let mut old = self.printed_parts.iter().filter(|(own, _)| *own != HEAD);
        let is_same = |(source, print): (&String, &String)| {
            // A view that was taken away took no part along.
            now.parts.get(source).is_none_or(|now| now == print)
        };
        !self.printed_parts.is_empty() && old.all(is_same)
    }

    /// Whether the title block says what it said in the print.
    pub(super) fn has_head_of(&self, now: &SeenPrint) -> bool {
        self.printed_parts.get(HEAD) == now.parts.get(HEAD)
    }

    /// Moves views on the paper. Those that stand in line with them go along on the line they share.
    fn shift_views(
        &mut self,
        keys: &[&str],
        by: DVec2,
        stands: &[SheetView],
    ) -> Result<(), CommandError> {
        for line in LINES {
            let own = line.number(by);
            let leaders = keys.iter().map(|key| self.leader(key, line, stands));
            let leaders: BTreeSet<String> = leaders.collect();
            let step = line.along(own);
            for key in leaders {
                if let Some(view) = self.view_mut(&key).filter(|_| own != 0.0) {
                    view.at = farther(DVec2::from_array(view.at), step)?.to_array();
                    view.by_hand = true;
                }
            }
        }
        for key in keys {
            if let Some(view) = self.view_mut(key) {
                view.by_hand = true;
            }
        }
        Ok(())
    }

    fn show_all(&mut self) {
        for change in self.changes.values_mut() {
            change.hidden = false;
        }
        self.changes.retain(|_, change| !change.says_nothing());
    }
}

/// The place of the thing with this key, or with it as a further one. A number without room is not there to be changed.
pub(super) fn find(sheet: &Sheet, key: &str) -> Option<usize> {
    let place = |is_it: &dyn Fn(&Thing) -> bool| {
        let mut things = sheet.things.iter();
        things.position(|thing| thing.is_drawn() && is_it(thing))
    };
    let own = place(&|thing| thing.key == key);
    own.or_else(|| place(&|thing| thing.also.iter().any(|also| also == key)))
}

fn is_drawn(sheet: Option<&Sheet>, view: &str) -> bool {
    let mut views = sheet.into_iter().flat_map(|sheet| &sheet.views);
    views.any(|own| own.key == view)
}

pub(super) fn wrong_scale() -> CommandError {
    let (low, high) = (SCALES.start(), SCALES.end());
    bad(
        "scale",
        format!("must be between {low} and {high}, 20 for 1:20"),
        format!("muss zwischen {low} und {high} liegen, 20 für 1:20"),
    )
}

fn nothing_by_hand() -> CommandError {
    refused(
        "Nothing was changed by hand there.",
        "Dort wurde nichts von Hand geändert.",
    )
}

/// Which views could not stay in line when a plan was laid out anew.
fn said_lost(drawing: &Drawing, lost: &[(String, Line, String)]) -> Option<Message> {
    let name = |key: &str| drawing.view(key).map_or(key, Placed::called).to_owned();
    let pairs = |and: &str, open: char, close: char| {
        let all = lost.iter().map(|(own, _, other)| {
            let (own, other) = (name(own), name(other));
            format!("{open}{own}{close} {and} {open}{other}{close}")
        });
        all.collect::<Vec<_>>().join(", ")
    };
    (!lost.is_empty()).then(|| {
        Message::new(
            format!(
                "There is no room to keep these views in line: {}. A larger paper or a smaller scale helps.",
                pairs("and", '“', '”')
            ),
            format!(
                "In der Flucht ließen sich nicht halten: {}. Ein größeres Papier oder ein kleinerer Maßstab hilft.",
                pairs("und", '„', '“')
            ),
        )
    })
}

/// How many changes were taken back.
fn said_back(count: usize) -> Message {
    Message::new(
        format!("{count} {} taken back.", plural(count, "change", "changes")),
        format!(
            "{count} {} zurückgenommen.",
            plural(count, "Änderung", "Änderungen")
        ),
    )
}

pub(super) fn unknown_key(key: &str) -> CommandError {
    bad(
        "things",
        format!("“{key}” is not on this plan; plancontents lists what is"),
        format!("„{key}“ steht nicht auf diesem Plan; „planinhalt“ zeigt seinen Inhalt"),
    )
}

/// The key under which the change of a thing is kept so far.
pub(super) fn old_key<'a>(drawing: &'a Drawing, thing: &Thing) -> Option<&'a str> {
    let mut keys = drawing.changes.keys();
    keys.nth(thing.change?).map(String::as_str)
}

/// What a thing goes along with, from the nearest on.
fn over<'a>(things: &'a [Thing], thing: &Thing) -> impl Iterator<Item = (usize, &'a Thing)> {
    let get = |thing: &Thing| {
        let at = usize::try_from(thing.within?).ok()?;
        Some((at, things.get(at)?))
    };
    let first = get(thing);
    // No thing is within itself, but a bound costs nothing.
    std::iter::successors(first, move |(_, thing)| get(thing)).take(things.len())
}

fn is_within(things: &[Thing], thing: &Thing, picked: &BTreeSet<usize>) -> bool {
    over(things, thing).any(|(at, _)| picked.contains(&at))
}

/// What is hidden of that which a thing belongs to, unless it is shown again as well.
fn hidden_over(things: &[Thing], thing: &Thing, picked: &BTreeSet<usize>) -> Option<usize> {
    let mut over = over(things, thing);
    let last = over.find(|(at, own)| own.is_hidden && !picked.contains(at));
    last.map(|(at, _)| at)
}

/// A place on the paper moved once more, in thousandths of a millimetre.
fn farther(at: DVec2, by: DVec2) -> Result<DVec2, CommandError> {
    let to = at + by;
    if to.abs().max_element() > FARTHEST {
        let most = FARTHEST / 1000.0;
        return Err(refused(
            format!("Nothing can stand farther than {most} m from its place."),
            format!("Weiter als {most} m lässt sich nichts verschieben."),
        ));
    }
    Ok((to * 1000.0).round() / 1000.0)
}

/// The answer of a command that made plans.
pub(super) fn with_ids(ids: &[u64]) -> Value {
    match ids {
        [one] => json!({ "drawing": one }),
        ids => json!({ "drawing": ids.first(), "drawings": ids }),
    }
}

pub(super) fn scale_words(scale: f64, language: Language) -> String {
    let language = match language {
        Language::German => frato_command::Language::German,
        Language::English => frato_command::Language::English,
    };
    let digits = if scale.fract() == 0.0 { 0 } else { 1 };
    format!("1:{}", frato_command::number(scale, digits, language))
}

fn said_made(drawing: &Drawing) -> Message {
    let (id, name) = (drawing.id, &drawing.name);
    let paper = drawing.paper.to_uppercase();
    let scale = |language| scale_words(drawing.scale, language);
    Message::new(
        format!("Plan {id} “{name}”: {paper}, {}.", scale(Language::English)),
        format!("Plan {id} „{name}“: {paper}, {}.", scale(Language::German)),
    )
}

/// Many plans that were made in one step, in one sentence.
fn said_several(
    new: &[Arc<Drawing>],
    set: Option<(String, String)>,
    remarks: &[(String, Message)],
) -> Message {
    let count = new.len();
    let scales = new.iter().map(|own| own.scale);
    let (least, most) = scales.fold((f64::INFINITY, 0.0_f64), |(least, most), own| {
        (least.min(own), most.max(own))
    });
    let [en, de] = [Language::English, Language::German].map(|language| {
        let [least, most] = [least, most].map(|own| scale_words(own, language));
        match language {
            _ if least == most => least,
            Language::English => format!("{least} to {most}"),
            Language::German => format!("{least} bis {most}"),
        }
    });
    let (in_en, in_de) = match set {
        Some((en, de)) => (
            format!(" in the plan set {en}"),
            format!(" im Plansatz {de}"),
        ),
        None => Default::default(),
    };
    let on: BTreeSet<&str> = remarks.iter().map(|(name, _)| name.as_str()).collect();
    let (more_en, more_de) = match on.len() {
        0 => Default::default(),
        on => (
            format!(" There is something to say about {on} of them:"),
            format!(" Zu {on} davon gibt es etwas zu sagen:"),
        ),
    };
    Message::new(
        format!("{count} plans made{in_en}, {en}.{more_en}"),
        format!("{count} Pläne angelegt{in_de}, {de}.{more_de}"),
    )
}

/// What there is to say about many things, one sentence for each kind of remark with the first few names. Remarks are of one
/// kind if only numbers and names in them differ.
pub(super) fn summed(remarks: Vec<(String, Message)>) -> Vec<Message> {
    let kind = |note: &Message| {
        let mut is_name = false;
        let letters = note.de.chars().filter(|own| {
            match own {
                '„' => is_name = true,
                '“' => is_name = false,
                _ => {}
            }
            !is_name && !own.is_ascii_digit()
        });
        letters.collect::<String>()
    };
    let mut kinds: Vec<(String, Message, Vec<String>, bool)> = Vec::new();
    for (name, note) in remarks {
        let own = kind(&note);
        match kinds.iter_mut().find(|(other, ..)| *other == own) {
            Some((_, first, names, is_same)) => {
                *is_same &= *first == note;
                if names.last() != Some(&name) {
                    names.push(name);
                }
            }
            None => kinds.push((own, note, vec![name], true)),
        }
    }
    let more = kinds.len().saturating_sub(MOST_KINDS);
    let said = kinds
        .into_iter()
        .take(MOST_KINDS)
        .map(|(_, note, mut names, is_same)| {
            let list = |names: &[String], language| {
                let (open, close) = match language {
                    Language::English => ('“', '”'),
                    Language::German => ('„', '“'),
                };
                let more = names.len().saturating_sub(MOST_SINGLE);
                let own = names.iter().take(MOST_SINGLE);
                let own: Vec<String> = own.map(|name| format!("{open}{name}{close}")).collect();
                let own = own.join(", ");
                match (more, language) {
                    (0, _) => own,
                    (_, Language::English) => format!("{own} and {more} more"),
                    (_, Language::German) => format!("{own} und {more} weitere"),
                }
            };
            let others = if is_same {
                Vec::new()
            } else {
                names.split_off(names.len().min(1))
            };
            let [mut en, mut de] = [Language::English, Language::German].map(|language| {
                let own = note.get(match language {
                    Language::English => frato_command::Language::English,
                    Language::German => frato_command::Language::German,
                });
                format!("{}: {own}", list(&names, language))
            });
            if !others.is_empty() {
                en.push_str(&format!(
                    " Much the same on {}.",
                    list(&others, Language::English)
                ));
                de.push_str(&format!(
                    " Ähnlich bei {}.",
                    list(&others, Language::German)
                ));
            }
            Message { en, de, ..note }
        });
    let mut said: Vec<Message> = said.collect();
    if more > 0 {
        said.push(Message::new(
            format!(
                "And {more} more {} of remarks.",
                plural(more, "kind", "kinds")
            ),
            format!(
                "Und {more} weitere {} Hinweise.",
                plural(more, "Art", "Arten")
            ),
        ));
    }
    said
}

/// Several answers one under the other, as many as can be read.
fn in_lines(lines: &[Message]) -> Option<Message> {
    let more = lines.len().saturating_sub(MOST_LINES);
    let join = |of: fn(&Message) -> &str, rest: &str| {
        let own = lines.iter().take(MOST_LINES).map(of);
        let mut own: Vec<String> = own.map(str::to_owned).collect();
        if more > 0 {
            own.push(format!("… {more} {rest}"));
        }
        own.join("\n")
    };
    (!lines.is_empty()).then(|| {
        Message::new(
            join(|line| &line.en, "more"),
            join(|line| &line.de, "weitere"),
        )
    })
}

fn no_rows() -> CommandError {
    bad(
        "sheathing",
        "This kind of plan cannot show fastening rows. Use a wall, floor or roof view looking squarely at the sheet, with layers=all.",
        "Diese Planart zeigt keine Befestigungsreihen. Nimm eine Ansicht von Wand, Decke oder Dach senkrecht auf die Platte mit inhalt=alles.",
    )
}
