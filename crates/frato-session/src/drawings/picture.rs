//! What a plan looks like now, and what of that is kept until something changes.
//!
//! What is seen of the parts takes nearly all of the time, and it stays the same while things on the paper are moved,
//! hidden or brought to another scale. So it is kept apart from the sheet, and the window has it found out beside itself:
//! what needs the drawing is put together at once, and the hidden lines are worked out on a thread of their own.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use frato_command::{
    CommandError, DrawingState, DrawingView, DrawnCircle, DrawnFill, DrawnLine, DrawnNumber,
    DrawnPiece, DrawnSheet, DrawnText, DrawnThing, DrawnView, Message, SheetImage, SheetText,
};
use frato_drawing::{
    DrawingError, Edits, Language, LineKind, Moves, OwnContent, PlanInput, Sheet, SheetSettings,
    SheetView, ThingKind, ValueText, Writing,
};
use frato_geom::DVec2;
use frato_timber::{ElementId, Model};
use serde_json::{Value, json};

use super::anchor::{Origins, origins};
use super::loose::{Guess, guesses};
use super::of_part::said_of_part;
use super::on_side::{Sides, Sight};
use super::on_wall::Walls;
use super::own::drawn::{Around, north_way};
use super::own::{Dimension, Kind, Own, whole_in};
use super::own_commands::on_paper;
use super::plan_sets::{Says, SetsNow};
use super::seen::{Ask, Print, Seen, Work, state_of};
use super::shortened;
use super::shown::told;
use super::stored::{Drawing, Placed, source_of};
use super::words;
use crate::commands::refused;
use crate::doc::{Doc, PRODUCTION};
use crate::engine::Engine;
use crate::permit::Shared;
use crate::plan_sheets::drawing_list::State;
use crate::plan_sheets::{Request, Scope, is_overview, said_gone};
use crate::session::Session;
use crate::sheets::{drawing_message, paper_key};

/// The pictures of so many plans are kept, the ones asked for last.
const MOST_KEPT: usize = 6;

/// A plan on its paper.
#[derive(Clone)]
pub(super) struct Page {
    pub drawing: Arc<Drawing>,
    pub request: Request,
    pub settings: SheetSettings,
    /// What its set says about it.
    pub says: Says,
    pub seen: Arc<Seen>,
    pub sheet: Arc<Sheet>,
    pub drawn: Arc<DrawnSheet>,
    /// What is written on each thing that somebody put there, or was as long as it could be drawn.
    pub numbers: Arc<BTreeMap<u64, Vec<String>>>,
    /// Note tips before the drawing puts them on the paper.
    pub note_tips: Arc<BTreeMap<u64, DVec2>>,
}

/// A state of the drawing for which something was found out.
#[derive(Clone)]
struct When {
    doc: Arc<Doc>,
    /// The number of the state that it was last found to be right for, and of the one that it was last found wrong for.
    right: u64,
    wrong: Option<u64>,
}

impl When {
    fn now(session: &Session) -> Self {
        Self {
            doc: session.history.snapshot(),
            right: session.history.state_id(),
            wrong: None,
        }
    }

    /// Whether plans still show the same as then.
    fn is_still(&mut self, now: &Self) -> bool {
        if self.right == now.right {
            return true;
        }
        if self.wrong == Some(now.right) {
            return false;
        }
        if is_alike(&self.doc, &now.doc) {
            *self = now.clone();
            return true;
        }
        self.wrong = Some(now.right);
        false
    }
}

/// What is known of one plan.
struct Kept {
    id: u64,
    asks: Vec<Ask>,
    when: When,
    seen: Result<Arc<Seen>, CommandError>,
    page: Option<Page>,
}

type Found = Result<Seen, DrawingError>;

/// What is found out about a plan beside the caller.
struct Beside {
    id: u64,
    asks: Vec<Ask>,
    when: When,
    stop: Arc<AtomicBool>,
    work: JoinHandle<Found>,
}

impl Beside {
    /// Waits for it if it is not done.
    fn done(self) -> Kept {
        let seen = match self.work.join() {
            Ok(found) => found.map_err(|error| undrawn(&error)),
            Err(_) => Err(refused(
                "The plan could not be drawn.",
                "Der Plan ließ sich nicht zeichnen.",
            )),
        };
        Kept {
            id: self.id,
            asks: self.asks,
            when: self.when,
            seen: seen.map(Arc::new),
            page: None,
        }
    }
}

/// The pictures of the plans that were asked for last, the newest at the end.
#[derive(Default)]
pub(crate) struct Pictures {
    kept: Vec<Kept>,
    /// One at a time.
    beside: Option<Beside>,
    /// What the plans of one state of the drawing have in common.
    shared: Option<(When, Shared)>,
    /// What the sets come to, with the number of the state for which that was found out.
    pub(super) sets: RefCell<Option<(u64, Arc<SetsNow>)>>,
    revision: u64,
}

impl Drop for Pictures {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Pictures {
    /// Forgets all, because something besides the drawing changed.
    pub fn clear(&mut self) {
        self.stop();
        self.beside = None;
        self.shared = None;
        self.sets.take();
        self.kept.clear();
    }

    /// Nobody wants to know any more what is found out just now.
    fn stop(&mut self) {
        if let Some(own) = &self.beside {
            own.stop.store(true, Ordering::Relaxed);
        }
    }

    fn of(&self, id: u64) -> Option<&Kept> {
        self.kept.iter().find(|own| own.id == id)
    }

    /// The last sheet of the plan stays while there is no newer one.
    fn put(&mut self, mut own: Kept) {
        let old = self.kept.iter_mut().find(|old| old.id == own.id);
        own.page = old.and_then(|old| old.page.take());
        self.kept.retain(|old| old.id != own.id);
        self.kept.push(own);
        let more = self.kept.len().saturating_sub(MOST_KEPT);
        self.kept.drain(..more);
    }

    fn next_revision(&mut self) -> u64 {
        self.revision += 1;
        self.revision
    }
}

/// Whether two states of a drawing show the same on plans.
fn is_alike(old: &Arc<Doc>, new: &Arc<Doc>) -> bool {
    if Arc::ptr_eq(old, new) {
        return true;
    }
    let old = Doc {
        drawings: new.drawings.clone(),
        printed: new.printed.clone(),
        printed_in: new.printed_in.clone(),
        printed_plans: new.printed_plans.clone(),
        ..Doc::clone(old)
    };
    old == **new
}

pub(super) fn undrawn(error: &DrawingError) -> CommandError {
    CommandError::Refused(drawing_message(error))
}

pub(super) fn why(error: &CommandError) -> Message {
    match error {
        CommandError::Refused(why)
        | CommandError::NotAvailable(why)
        | CommandError::BadParameter { message: why, .. } => why.clone(),
        CommandError::Unknown(id) => Message::new(id.clone(), id.clone()),
    }
}

pub(super) fn language_of(request: &Request) -> Language {
    if request.german {
        Language::German
    } else {
        Language::English
    }
}

impl Drawing {
    /// A file also records the layout and hand edits, but not later print marks.
    pub(super) fn layout_stamp(&self, north: Option<f64>) -> Option<[u8; 32]> {
        use super::own::{Kind, drawn::SignOf};
        use sha2::{Digest, Sha256};
        let arrow = self
            .own
            .iter()
            .any(|o| matches!(&o.kind, Kind::Sign(s) if s.sign == SignOf::North));
        let mut layout = self.clone();
        layout.printed = None;
        layout.printed_parts.clear();
        let data = serde_json::to_vec(&(layout, north.filter(|_| arrow))).ok()?;
        Some(Sha256::digest(data).into())
    }
}

impl Session {
    /// What a kept plan shows, with the number it has today.
    pub(crate) fn drawing_request(&self, drawing: &Drawing) -> Result<Request, CommandError> {
        let mut request = drawing.request().ok_or_else(|| {
            let name = &drawing.name;
            refused(
                format!("The plan “{name}” was made by a newer version of FratoCAD, which can draw it."),
                format!("Der Plan „{name}“ stammt aus einer neueren Version von FratoCAD, nur die kann ihn zeichnen."),
            )
        })?;
        // That of a sheet of a permit is no matter of what is on it.
        if request.permit.is_none() {
            let number = drawing.number.clone();
            request.number = number.unwrap_or_else(|| self.number_now(&request));
        }
        request.fasteners.looks = drawing.fastener_looks(1);
        Ok(request)
    }

    pub(super) fn drawing_settings(&self, drawing: &Drawing, request: &Request) -> SheetSettings {
        SheetSettings {
            orientation: drawing.orientation(),
            ..self.sheet_settings(drawing.paper(), language_of(request))
        }
    }

    /// What has to be asked of the parts for a plan as they are now, first of all what it was made for.
    pub(super) fn asked_for(&self, drawing: &Drawing) -> Result<Vec<Ask>, CommandError> {
        let request = self.drawing_request(drawing)?;
        let doc = self.history.state();
        let number = request.number.clone();
        let marks = |request: &Request| {
            request.permit.filter(|ask| ask.kind().is_ground())?;
            let set = doc.drawings.set_of(drawing.id)?;
            Some(self.sets_now().traces(set.id, drawing.id))
        };
        let mut asks = vec![Ask {
            source: 1,
            traces: marks(&request),
            request,
            dresses: drawing.dresses(1, doc),
        }];
        asks.extend(drawing.shown_sources().into_iter().filter_map(|source| {
            let mut request = drawing.request_from(source, &doc.model)?;
            request.number.clone_from(&number);
            request.fasteners.looks = drawing.fastener_looks(source);
            Some(Ask {
                source,
                traces: marks(&request),
                request,
                dresses: drawing.dresses(source, doc),
            })
        }));
        Ok(asks)
    }

    /// Whether a plan shows now what was printed. `shared` serves for several plans one after the other.
    pub(crate) fn drawing_print_state(&self, drawing: &Drawing, shared: &Shared) -> State {
        let now = self.print_state_with(drawing, shared);
        now.zip(drawing.printed.as_deref())
            .map_or(State::Stale, |(now, saved)| {
                let state = self.history.state().print_state(saved, &now.whole);
                if state == State::Current && !drawing.has_head_of(&now) {
                    State::Stale
                } else {
                    state
                }
            })
    }

    pub(crate) fn drawing_matches(
        &self,
        id: u64,
        saved: &str,
        layout: Option<[u8; 32]>,
        shared: &Shared,
    ) -> bool {
        let doc = self.history.state();
        !self.is_asleep(id)
            && doc
                .drawings
                .get(id)
                .filter(|drawing| {
                    layout.is_some() && drawing.layout_stamp(doc.project.north) == layout
                })
                .and_then(|drawing| self.print_state_with(drawing, shared))
                .is_some_and(|now| doc.print_state(saved, &now.whole) == State::Current)
    }

    /// The state of what a plan shows now, as a print of it would keep it.
    pub(super) fn print_state_with(&self, drawing: &Drawing, shared: &Shared) -> Option<Print> {
        let asks = self.asked_for(drawing).ok()?;
        let head = drawing.head_state();
        let input = |request: &Request| self.kept_input(request, shared);
        Some(state_of(&asks, head.as_ref(), input))
    }

    /// What is seen of the parts if that is known. `may_wait` for what is being found out just now.
    fn seen_before(
        &mut self,
        id: u64,
        asks: &[Ask],
        may_wait: bool,
    ) -> Option<Result<Arc<Seen>, CommandError>> {
        let now = When::now(self);
        let pictures = &mut self.pictures;
        if let Some(own) = &mut pictures.beside {
            let is_wanted = own.id != id || own.asks == asks;
            // Once it was told to stop, nothing whole comes of it, even if undo brings its state back.
            let is_whole = !own.stop.load(Ordering::Relaxed);
            let is_right = is_whole && is_wanted && own.when.is_still(&now);
            if !is_right {
                own.stop.store(true, Ordering::Relaxed);
            }
            let is_done = own.work.is_finished() || (may_wait && is_right && own.id == id);
            if is_done && let Some(own) = pictures.beside.take().filter(|_| is_right) {
                pictures.put(own.done());
            }
        }
        let mut kept = pictures.kept.iter();
        let at = kept.position(|own| own.id == id && own.asks == asks)?;
        let mut own = pictures.kept.remove(at);
        let is_still = own.when.is_still(&now);
        let seen = is_still.then(|| own.seen.clone());
        pictures.kept.push(own);
        seen
    }

    /// What is seen of the parts, as it was kept or found out anew.
    pub(super) fn seen_now(&mut self, drawing: &Drawing) -> Result<Arc<Seen>, CommandError> {
        let (id, asks) = (drawing.id, self.asked_for(drawing)?);
        if let Some(seen) = self.seen_before(id, &asks, true) {
            return seen;
        }
        let seen = self.work_for(id, &asks).done(&AtomicBool::new(false));
        let seen = seen.map(Arc::new).map_err(|error| undrawn(&error));
        self.keep(id, asks, seen.clone());
        seen
    }

    /// What has to be done to see a plan. What was seen of it before is used as long as the parts are the same.
    fn work_for(&mut self, id: u64, asks: &[Ask]) -> Work {
        let now = When::now(self);
        let mut kept = self.pictures.kept.iter_mut();
        let known = kept.find(|own| own.id == id);
        let known = known.and_then(|own| own.when.is_still(&now).then(|| own.seen.clone()));
        let known = known.and_then(Result::ok);
        let language = asks
            .first()
            .map_or(Language::English, |ask| language_of(&ask.request));
        let shared = self.shared_now(now);
        let work = Work::new(asks, language, known.as_deref(), |request| {
            let (input, notes) = self.kept_input(request, &shared.1)?;
            let origins = self.origins_of(request, &input, &shared.1);
            Ok((input, notes, origins))
        });
        self.pictures.shared = Some(shared);
        work
    }

    /// Every plan of a house asks for all of it, so that is found out once. It has to be given back.
    fn shared_now(&mut self, now: When) -> (When, Shared) {
        let shared = self.pictures.shared.take();
        let shared = shared.filter(|own| own.0.right == now.right);
        shared.unwrap_or_else(|| (now, Shared::new(true)))
    }

    /// Which joint made which hole of the parts of a plan, and the walls of a ground plan.
    pub(super) fn origins_of(
        &self,
        request: &Request,
        input: &PlanInput,
        shared: &Shared,
    ) -> Origins {
        let all = self.with_engine(|engine| origins(input, engine));
        let mut all = all.unwrap_or_default();
        all.walls = request.ground.as_ref().and_then(|ask| {
            let doc = self.history.state().at_stage(ask.stage);
            let shown = doc.walls_among(&request.scope.parts_in(&doc));
            Walls::of(ask, &shown, &doc)
        });
        let is_house = request.ground.is_none() && !matches!(request.scope, Scope::Part(_));
        all.sides = is_house.then(|| Sides::of(self.history.snapshot(), input));
        if let Scope::Part(id) = request.scope {
            all.equals = self.equals_of(id, shared);
        }
        all
    }

    fn keep(&mut self, id: u64, asks: Vec<Ask>, seen: Result<Arc<Seen>, CommandError>) {
        let when = When::now(self);
        self.pictures.put(Kept {
            id,
            asks,
            when,
            seen,
            page: None,
        });
    }

    /// Keeps what was found out for a plan before it had its number.
    pub(super) fn keep_seen(&mut self, id: u64, asks: Vec<Ask>, seen: Arc<Seen>) {
        self.keep(id, asks, Ok(seen));
    }

    /// Sees to it that what is seen of the parts gets known, without waiting. False if it is known already, or if that
    /// is so at once.
    fn find_out(&mut self, id: u64, asks: Vec<Ask>) -> bool {
        if self.seen_before(id, &asks, false).is_some() {
            return false;
        }
        // One at a time, and not before the solids are there.
        let is_free = self.pictures.beside.is_none();
        if !(is_free && self.with_engine(Engine::is_worked_out).unwrap_or(false)) {
            return true;
        }
        let work = self.work_for(id, &asks);
        let stop = Arc::new(AtomicBool::new(false));
        let is_stopped = Arc::clone(&stop);
        let work = move || work.done(&is_stopped);
        let work = thread::Builder::new()
            .name("frato-plan".to_owned())
            .spawn(work);
        // Without a thread it is worked out here.
        let Ok(work) = work else { return false };
        self.pictures.beside = Some(Beside {
            id,
            asks,
            when: When::now(self),
            stop,
            work,
        });
        true
    }

    /// The plans with dimensions of one's own whose points stand on nothing any more, and what they say of it.
    pub(crate) fn loose_dimensions(&mut self) -> Vec<(String, Message)> {
        let doc = self.history.snapshot();
        let has_own = |own: &&Arc<Drawing>| {
            own.own
                .iter()
                .any(|own| own.may_be_loose() || own.has_cut())
        };
        let mut found = Vec::new();
        for drawing in doc.drawings.iter().filter(has_own) {
            let cuts = drawing.own.iter().any(Own::has_cut);
            if !cuts && let Some(said) = self.loose_in_short(drawing) {
                found.extend(said.map(|said| (drawing.name.clone(), said)));
                continue;
            }
            // What cannot be drawn says so itself.
            let Ok(page) = self.page_now(drawing) else {
                continue;
            };
            let around = self.around(&page.seen);
            let on = words::OnSheet {
                drawing: &page.drawing,
                sheet: &page.sheet,
                seen: &page.seen,
                around: &around,
                numbers: &page.numbers,
            };
            if cuts {
                for own in drawing.own.iter().filter(|own| own.has_cut()) {
                    let scene = page.seen.scene(&own.view, around.model);
                    if let Err(super::anchor::Away::Cut { element, joint }) =
                        own.now(scene, &around)
                    {
                        let name = words::own_name(own, &on);
                        found.push((
                            drawing.name.clone(),
                            words::missing_cut(name, around.model, element, joint),
                        ));
                    }
                }
            }
            let said = words::said_loose(&on, &BTreeSet::new());
            found.extend(said.map(|said| (drawing.name.clone(), said)));
        }
        found
    }

    /// The same for a plan that would have to be found out anew: only the parts that these dimensions hang on are looked at,
    /// and what lies at a point that has no mark on its own part. None if the plan is known, or if it is no more work as a
    /// whole.
    fn loose_in_short(&mut self, drawing: &Arc<Drawing>) -> Option<Option<Message>> {
        let mut drawing = Drawing::clone(&self.as_it_lies(drawing));
        let request = self.drawing_request(&drawing).ok()?;
        let asks = self.asked_for(&drawing).ok()?;
        if matches!(request.scope, Scope::Part(_)) {
            return None;
        }
        if self.seen_before(drawing.id, &asks, false).is_some() {
            return None;
        }
        drawing.own.retain(Own::may_be_loose);
        let shared = self.shared_now(When::now(self));
        let found = self.guessed(&mut drawing, &asks, &shared.1);
        let (found, loose) = found.unzip();
        let work = found.map(|found: BTreeMap<u64, PlanInput>| {
            Work::new(&asks, language_of(&request), None, |request| {
                let ask = asks.iter().find(|ask| std::ptr::eq(&ask.request, request));
                let input = ask.and_then(|ask| found.get(&ask.source));
                let input = input.cloned().unwrap_or_default();
                let origins = self.origins_of(request, &input, &shared.1);
                Ok((input, Vec::new(), origins))
            })
        });
        self.pictures.shared = Some(shared);
        let work = work?;
        if drawing.own.is_empty() {
            return Some(None);
        }
        let seen = work.done(&AtomicBool::new(false)).ok()?;
        let model = &self.history.state().model;
        let around = self.around(&seen);
        let own = drawing.own.iter();
        let own = own.filter_map(|own| own.now(seen.scene(&own.view, model), &around).ok());
        let own: Vec<_> = own.collect();
        let edits = Edits {
            changes: &[],
            own: &own,
            writing: *drawing.writing,
        };
        let settings = self.drawing_settings(&drawing, &request);
        let arrangement = drawing.arrangement(&seen.stands());
        let says = Says::default();
        let sheet = drawing.drawn((&seen, &says), &settings, arrangement, &edits);
        let sheet = sheet.ok()?;
        let last = self.pictures.of(drawing.id);
        let last = last.and_then(|own| own.page.as_ref());
        let last = last.map(|page| page.numbers.as_ref());
        let numbers = words::numbers_on(&drawing, &sheet, last);
        Some(words::said_loose(
            &words::OnSheet {
                drawing: &drawing,
                sheet: &sheet,
                seen: &seen,
                around: &around,
                numbers: &numbers,
            },
            &loose.unwrap_or_default(),
        ))
    }

    /// Takes the dimensions off the plan that surely stand on something, and gives what the rest is to be drawn from, by the
    /// numbers of its sources, with those that surely have a point on nothing. For them no edge has to be drawn.
    fn guessed(
        &self,
        drawing: &mut Drawing,
        asks: &[Ask],
        shared: &Shared,
    ) -> Option<(BTreeMap<u64, PlanInput>, BTreeSet<u64>)> {
        let model = &self.history.state().model;
        let mut of_views: BTreeMap<String, Vec<Own>> = BTreeMap::new();
        for own in &drawing.own {
            let view = of_views.entry(own.view.clone()).or_default();
            view.push(own.clone());
        }
        let (mut stay, mut loose) = (BTreeSet::new(), BTreeSet::new());
        let mut found = BTreeMap::new();
        for ask in asks {
            let is_here = |view: &&String| source_of(view).0 == ask.source;
            if !of_views.keys().any(|view| is_here(&view)) {
                continue;
            }
            let (input, _) = self.kept_input(&ask.request, shared).ok()?;
            let is_left_out = |id: &u64| input.views.iter().any(|view| view.without.contains(id));
            let shown = input.parts.iter().map(|part| part.id);
            let shown: BTreeSet<u64> = shown.filter(|id| !is_left_out(id)).collect();
            let (mut views, mut parts) = (BTreeSet::new(), BTreeSet::new());
            for (view, all) in of_views.iter().filter(|(view, _)| is_here(view)) {
                let (_, key) = source_of(view);
                let dimensions = all.iter().filter_map(|own| match &own.kind {
                    Kind::Dimension(dimension) => Some(dimension),
                    _ => None,
                });
                let dimensions: Vec<&Dimension> = dimensions.collect();
                // Without its view nothing of it is drawn.
                let Some(guesses) = guesses(&dimensions, key, &input, model) else {
                    continue;
                };
                for (own, guess) in all.iter().zip(guesses) {
                    let places = own.kind.places();
                    // Such places are known without a drawing, as long as their parts are there.
                    let is_plain = places.iter().all(|place| {
                        let mut parts = place.parts().into_iter();
                        place.is_plain() && parts.all(|part| shown.contains(&part.0))
                    });
                    let is_known = matches!(guess, Guess::Loose) && is_plain;
                    match guess {
                        Guess::Fast => continue,
                        Guess::Loose => {}
                        Guess::Unsure(beside) => parts.extend(beside),
                    }
                    if is_known {
                        loose.insert(own.id);
                    }
                    // A view without any part is none.
                    let needed = if is_known { 1 } else { usize::MAX };
                    let own_parts = places.into_iter().flat_map(|place| place.parts());
                    parts.extend(own_parts.take(needed).map(|part| part.0));
                    views.insert(key.to_owned());
                    stay.insert(own.id);
                }
            }
            found.insert(ask.source, input.only(&views, &parts));
        }
        drawing.own.retain(|own| stay.contains(&own.id));
        Some((found, loose))
    }

    /// The plan as it looks now. `drawing` may have changes that are not in the document yet.
    pub(super) fn page_now(&mut self, drawing: &Arc<Drawing>) -> Result<Page, CommandError> {
        let drawing = &self.as_it_lies(drawing);
        let request = self.drawing_request(drawing)?;
        let seen = self.seen_now(drawing)?;
        let settings = self.drawing_settings(drawing, &request);
        let says = self.says_of(drawing);
        let last = self.pictures.of(drawing.id);
        let last = last.and_then(|own| own.page.as_ref());
        let old = last.filter(|page| {
            Arc::ptr_eq(&page.seen, &seen)
                && page.settings == settings
                && page.says == says
                && (Arc::ptr_eq(&page.drawing, drawing) || *page.drawing == **drawing)
        });
        if let Some(page) = old {
            return Ok(page.clone());
        }
        let last = last.map(|page| Arc::clone(&page.numbers));
        let stands = seen.stands();
        let model = &self.history.state().model;
        let changes = drawing.by_hand(|view| seen.scene(view, model));
        let around = self.around(&seen);
        let own = drawing.own.iter();
        let own = own.filter_map(|own| own.now(seen.scene(&own.view, model), &around).ok());
        let own: Vec<_> = own.collect();
        let note_tips = own
            .iter()
            .filter_map(|own| match &own.content {
                OwnContent::Note(note) => note.tip.map(|tip| (own.id, tip)),
                _ => None,
            })
            .collect();
        let edits = Edits {
            changes: &changes,
            own: &own,
            writing: *drawing.writing,
        };
        let arrangement = drawing.arrangement(&stands);
        let sheet = drawing.drawn((&seen, &says), &settings, arrangement, &edits);
        let sheet = Arc::new(sheet.map_err(|error| undrawn(&error))?);
        let numbers = Arc::new(words::numbers_on(drawing, &sheet, last.as_deref()));
        let gone = said_gone();
        let (is_gone, mut of_parts): (Vec<Message>, Vec<Message>) =
            seen.notes.iter().cloned().partition(|note| *note == gone);
        let model = &self.history.state().model;
        // The window shows only the first one at once, and a wrong length is worse than a missing number.
        let mut notices: Vec<Message> = says.notices(&drawing.name);
        notices.extend(shortened::said_of_views(&sheet));
        notices.extend(said_of_part(drawing, &sheet, seen.equals(), model));
        let on_sheet = words::OnSheet {
            drawing,
            sheet: &sheet,
            seen: &seen,
            around: &around,
            numbers: &numbers,
        };
        notices.extend(words::section_notices(self, &on_sheet));
        notices.extend(words::own_notices(on_sheet));
        notices.extend(words::of_views(drawing, &sheet, &stands, model));
        notices.extend(self.parts_gone(drawing, &seen));
        notices.extend(is_gone);
        let views = seen.views();
        let has_list = !is_overview(&request);
        self.ground_notices(drawing, &sheet, &seen, &mut of_parts);
        of_parts.extend(self.said_placeless(&sheet));
        let more = words::notices(drawing, &sheet, &views, has_list, &of_parts);
        notices.extend(more);
        let gaps = seen.fastener_gaps();
        notices.extend(words::of_fasteners(&gaps, &self.history.state().model));
        if drawing.sheathing() == "rows" {
            notices.push(self.said_of_fixings(&seen, &sheet));
        }
        let drawn = DrawnSheet {
            revision: self.pictures.next_revision(),
            notices,
            ..drawn_of(&sheet, drawing, (&seen, &stands), self.history.state())
        };
        let page = Page {
            drawing: Arc::clone(drawing),
            request,
            settings,
            says,
            seen,
            sheet,
            drawn: Arc::new(drawn),
            numbers,
            note_tips: Arc::new(note_tips),
        };
        let mut kept = self.pictures.kept.iter_mut();
        if let Some(own) = kept.find(|own| own.id == drawing.id) {
            own.page = Some(page.clone());
        }
        Ok(page)
    }

    /// A plan with the numbers that are written on it now, and its page is that of the plan as it was drawn.
    pub(super) fn with_numbers(&mut self, drawing: &Arc<Drawing>, page: &Page) -> Arc<Drawing> {
        let mut next = Drawing::clone(drawing);
        for own in &mut next.own {
            if let Some(numbers) = page.numbers.get(&own.id) {
                own.numbers.clone_from(numbers);
            }
        }
        if next == **drawing {
            return Arc::clone(drawing);
        }
        let next = Arc::new(next);
        let mut kept = self.pictures.kept.iter_mut();
        let kept = kept.find(|own| own.id == next.id);
        if let Some(page) = kept.and_then(|own| own.page.as_mut())
            && *page.drawing == **drawing
        {
            page.drawing = Arc::clone(&next);
        }
        next
    }

    /// What the points of things on a plan depend on.
    pub(super) fn around<'a>(&'a self, seen: &'a Seen) -> Around<'a> {
        let doc = self.history.state();
        Around {
            doc,
            model: &doc.model,
            planes: seen.planes(),
            north: doc.project.north.map(north_way),
            session: self,
            seen,
        }
    }

    /// Says how many of the parts are gone that somebody chose one by one, for the plan or for a view of it.
    fn parts_gone(&self, drawing: &Drawing, seen: &Seen) -> Vec<Message> {
        let doc = self.history.state();
        let first = seen.requests().next().map(|(_, request)| &request.scope);
        let own = seen.requests().filter(|(source, request)| {
            // Most views show the parts of the plan, and that is said once.
            *source == 1 || Some(&request.scope) != first
        });
        let said = own.filter_map(|(source, request)| {
            let Scope::Ids(ids) = &request.scope else {
                return None;
            };
            let gone = ids.iter().filter(|id| !doc.contains(ElementId(**id)));
            let gone = gone.count();
            let of = if source == 1 {
                None
            } else {
                Some(drawing.name_of_source(source))
            };
            (gone > 0).then(|| words::parts_gone(gone, ids.len(), of.as_deref()))
        });
        said.collect()
    }

    // ---- what the window sees ----

    pub(crate) fn drawing_views(&self) -> Vec<DrawingView> {
        let all = self.history.state().drawings.iter().map(|own| {
            let number = self.sheet_number(own);
            DrawingView {
                id: own.id,
                name: own.name.clone(),
                number,
                paper: paper_key(own.paper()).to_uppercase(),
                scale: self.likely_scale(own),
                place: self.place_in_set(own.id),
                asleep: self.why_asleep(own),
            }
        });
        all.collect()
    }

    /// The number that stands on the sheet of a plan.
    pub(crate) fn sheet_number(&self, drawing: &Drawing) -> String {
        if let Some(number) = self.says_of(drawing).number() {
            return number.to_owned();
        }
        if let (Some(id), None) = (drawing.part_shown(), &drawing.number) {
            let number = self.history.state().number(PRODUCTION, ElementId(id));
            return number.map(|own| own.to_string()).unwrap_or_default();
        }
        let request = self.drawing_request(drawing);
        request.map(|request| request.number).unwrap_or_default()
    }

    /// The scale that the title block of a plan names, if that is known without drawing it.
    fn known_scale(&self, drawing: &Drawing) -> Option<f64> {
        // On the sheet of a part every view shows it, so that needs no picture.
        if drawing.part_shown().is_some() {
            return drawing.scale_with(|_| true);
        }
        let kept = self.pictures.of(drawing.id);
        let kept = kept.filter(|own| own.when.right == self.history.state_id());
        let page = kept.and_then(|own| {
            let page = own.page.as_ref()?;
            let seen = own.seen.as_ref().ok()?;
            Arc::ptr_eq(&page.seen, seen).then_some(page)
        });
        let page = page.filter(|page| has_scales_of(&page.drawing, drawing));
        let drawn = page.map(|page| page.sheet.scale);
        drawn.or_else(|| drawing.only_scale())
    }

    /// The scale that the title block of a plan names.
    pub(super) fn named_scale(&mut self, drawing: &Arc<Drawing>) -> f64 {
        self.known_scale(drawing).unwrap_or_else(|| {
            let page = self.page_now(drawing);
            page.map_or(drawing.scale, |page| page.sheet.scale)
        })
    }

    /// The same without waiting for a sheet: by which views have parts, and else as the last sheet had it.
    fn likely_scale(&self, drawing: &Drawing) -> f64 {
        let model = &self.history.state().model;
        let has_parts = |view: &Placed| {
            let request = match source_of(&view.id).0 {
                1 => drawing.request(),
                source => drawing.request_from(source, model),
            };
            request.is_some_and(|request| !self.plan_scope(&request.scope).is_empty())
        };
        let known = self.known_scale(drawing);
        let known = known.or_else(|| drawing.scale_with(has_parts));
        let last = self.pictures.of(drawing.id);
        let last = last.and_then(|own| own.page.as_ref());
        let last = last.filter(|page| has_scales_of(&page.drawing, drawing));
        let last = last.map(|page| page.sheet.scale);
        known.or(last).unwrap_or(drawing.scale)
    }

    /// The plan as far as it is known, without waiting for anything that takes long.
    pub(crate) fn drawing_state(&mut self, id: u64) -> Option<DrawingState> {
        let drawing = Arc::clone(self.history.state().drawings.get(id)?);
        let asks = self.asked_for(&drawing);
        let is_working = asks.is_ok_and(|asks| self.find_out(id, asks));
        let page = if is_working {
            None
        } else {
            Some(self.page_now(&drawing))
        };
        let last = self.pictures.of(id).and_then(|own| own.page.as_ref());
        let last = last.map(|page| Arc::clone(&page.drawn));
        Some(match page {
            Some(Ok(page)) => DrawingState {
                sheet: Some(page.drawn),
                ..DrawingState::default()
            },
            page => DrawingState {
                sheet: last,
                is_working,
                refused: page.and_then(Result::err).map(|error| why(&error)),
            },
        })
    }

    pub(crate) fn drawing_part(&self, id: u64, place: [f64; 2]) -> Option<u64> {
        // The last picture outlives a plan that was thrown away.
        self.history.state().drawings.get(id)?;
        let page = self.pictures.of(id)?.page.as_ref()?;
        let at = DVec2::from_array(place);
        let views = page.sheet.views.iter().rev();
        let mut views = views.filter(|view| {
            let is_in = at.cmpge(view.low).all() && at.cmple(view.high).all();
            is_in && !is_hidden(&page.sheet, &view.key)
        });
        // The one that is drawn last lies over the others.
        views.find_map(|view| page.seen.part_at(view, at))
    }

    /// How the part is called whose edge lies at a place on the paper. A corner itself belongs to no face, so it is what
    /// lies right beside it.
    pub(crate) fn drawing_name(&self, id: u64, place: [f64; 2]) -> Option<String> {
        const BESIDE: f64 = 0.05;
        let [x, y] = place;
        let around = [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
        let around = around.map(|(right, up)| [x + right * BESIDE, y + up * BESIDE]);
        let mut parts = std::iter::once(place).chain(around);
        let part = parts.find_map(|at| self.drawing_part(id, at))?;
        let name = self.history.state().model.element(ElementId(part))?;
        let name = name.attributes.name.trim();
        (!name.is_empty()).then(|| name.to_owned())
    }

    /// A number as the plan writes it, with what a command says about it.
    pub(crate) fn number_on_plan(
        &self,
        id: u64,
        number: DrawnNumber,
        says: &Value,
    ) -> Option<String> {
        let drawing = self.history.state().drawings.get(id)?;
        let page = self.pictures.of(id)?.page.as_ref()?;
        let input = page.seen.input();
        let word = |name: &str| says.get(name).and_then(Value::as_str).unwrap_or_default();
        let step = says.get("round").and_then(Value::as_f64);
        let text = ValueText {
            before: word("before").to_owned(),
            after: word("after").to_owned(),
            writing: Writing {
                unit: serde_json::from_value(json!(word("unit"))).ok(),
                step: step.filter(|step| *step > 0.0),
            },
        };
        let (plan, language) = (*drawing.writing, page.settings.language);
        Some(match number {
            DrawnNumber::Length(value) => text.length(value, plan, input.figures, language),
            DrawnNumber::Round(diameter) => {
                text.round(diameter, word("kind") == "radius", language)
            }
            DrawnNumber::Height(z) => {
                let zero = page.seen.zero(self).or(input.zero);
                text.height(z - zero.unwrap_or(0.0), plan, language)
            }
        })
    }
}

fn is_hidden(sheet: &Sheet, view: &str) -> bool {
    let mut things = sheet.things.iter();
    things.any(|thing| thing.key == view && thing.is_hidden)
}

/// What is round in a view and drawn on this paper.
fn circles_in(view: &SheetView, seen: &Seen) -> Vec<DrawnCircle> {
    let scale = if view.scale > 0.0 { view.scale } else { 1.0 };
    let (plan, key) = seen.plan_of(&view.key);
    let rounds = plan.rounds(key).iter();
    let circles = rounds.map(|own| DrawnCircle {
        middle: on_paper(view, own.middle).to_array(),
        radius: if own.is_covered {
            0.0
        } else {
            own.diameter / 2.0 / scale
        },
    });
    circles.collect()
}

/// What of a line lies in a view on the paper.
fn within(view: &SheetView, [from, to]: [DVec2; 2]) -> Option<[DVec2; 2]> {
    let way = to - from;
    let (mut enters, mut leaves) = (0.0_f64, 1.0_f64);
    for (at, way, low, high) in [
        (from.x, way.x, view.low.x, view.high.x),
        (from.y, way.y, view.low.y, view.high.y),
    ] {
        if way.abs() < 1e-9 {
            if !(low..=high).contains(&at) {
                return None;
            }
            continue;
        }
        let ends = [(low - at) / way, (high - at) / way];
        enters = enters.max(ends[0].min(ends[1]));
        leaves = leaves.min(ends[0].max(ends[1]));
    }
    (enters < leaves).then(|| [from + way * enters, from + way * leaves])
}

/// The lines of a ground plan that points snap to though they are not drawn.
fn guides_in(view: &SheetView, (seen, model): (&Seen, &Model)) -> Vec<[[f64; 2]; 2]> {
    let walls = seen.scene(&view.key, model).origins.walls.as_ref();
    let lines = walls.map(Walls::unseen_lines).unwrap_or_default();
    let lines = lines
        .into_iter()
        .map(|line| line.map(|at| on_paper(view, at)));
    let lines = lines.filter_map(|line| within(view, line));
    lines.map(|line| line.map(|at| at.to_array())).collect()
}

/// The jambs of the openings in the walls of a ground plan, and of those that one sees from the side.
fn openings_in(view: &SheetView, (seen, model): (&Seen, &Model)) -> Vec<[[[f64; 2]; 2]; 2]> {
    let scene = seen.scene(&view.key, model);
    let openings = match (&scene.origins.walls, &scene.origins.sides) {
        (Some(walls), _) => walls.jambs(),
        (None, Some(sides)) => {
            let sight = Sight::of((view.right, view.up), scene.plan.input(), scene.view);
            sight.map(|sight| sides.jambs(&sight)).unwrap_or_default()
        }
        (None, None) => Vec::new(),
    };
    openings
        .into_iter()
        .map(|jambs| jambs.map(|line| line.map(|at| on_paper(view, at).to_array())))
        .collect()
}

/// A sheet as the window takes it.
fn drawn_of(
    sheet: &Sheet,
    drawing: &Drawing,
    seen: (&Seen, &[SheetView]),
    doc: &Doc,
) -> DrawnSheet {
    let model = &doc.model;
    let corners = |points: &[DVec2]| points.iter().map(|at| at.to_array()).collect();
    let areas = sheet.areas.iter().map(|area| DrawnFill {
        points: corners(&area.corners),
        grey: 0.0,
        thing: area.thing,
    });
    let shades = sheet.shades.iter().flat_map(|shade| {
        shade.pieces.iter().map(|corners_of| DrawnFill {
            points: corners(corners_of),
            grey: shade.grey,
            thing: shade.thing,
        })
    });
    let fills = sheet.fills.iter().map(|fill| DrawnFill {
        points: corners(&fill.points),
        grey: 0.0,
        thing: fill.thing,
    });
    let is_part = |thing: Option<u32>| {
        let index = thing.and_then(|thing| usize::try_from(thing).ok());
        let thing = index.and_then(|index| sheet.things.get(index));
        thing.is_some_and(|thing| matches!(thing.kind, ThingKind::Part | ThingKind::Fastener))
    };
    // What somebody drew is something to point at as well.
    let is_drawn = |thing: Option<u32>| {
        let index = thing.and_then(|thing| usize::try_from(thing).ok());
        let thing = index.and_then(|index| sheet.things.get(index));
        thing.is_some_and(|thing| matches!(thing.kind, ThingKind::OwnShape(_) | ThingKind::OwnArea))
    };
    let lines = sheet.lines.iter().map(|line| DrawnLine {
        rgb: line.kind.rgb(),
        width: line.width(),
        pattern: line.pattern(),
        points: corners(&line.points),
        thing: line.thing,
        is_edge: is_drawn(line.thing)
            || is_part(line.thing)
                && matches!(
                    line.kind,
                    LineKind::Cut
                        | LineKind::Layer
                        | LineKind::Visible
                        | LineKind::Edge
                        | LineKind::Hidden
                        | LineKind::Above
                ),
    });
    let texts = sheet.texts.iter().map(|text| DrawnText {
        text: SheetText {
            at: text.at.to_array(),
            height: text.height,
            width: text.width,
            is_bold: text.bold,
            text: text.content.clone(),
        },
        is_upright: text.upright,
        thing: text.thing,
    });
    let images = sheet.pictures.iter().map(|picture| SheetImage {
        at: picture.at.to_array(),
        size: picture.size.to_array(),
        pixels: picture.logo.size(),
        rgba: picture.logo.pixels().into(),
    });
    let things = sheet.things.iter().map(|thing| DrawnThing {
        key: thing.key.clone(),
        name: words::thing_name(thing, sheet, model),
        within: thing.within,
        elements: thing.parts.clone(),
        low: thing.low.to_array(),
        high: thing.high.to_array(),
        moved: thing.moved.to_array(),
        is_moved: thing.moved != DVec2::ZERO
            || thing.kind == ThingKind::View
                && drawing.view(&thing.key).is_some_and(|view| view.by_hand),
        can_move: thing.kind == ThingKind::View || thing.moves != Moves::Not,
        direction: match thing.moves {
            Moves::Up => Some([0.0, 1.0]),
            Moves::Right => Some([1.0, 0.0]),
            Moves::Freely | Moves::Not => None,
        },
        can_hide: thing.kind.can_hide(),
        is_hidden: thing.is_hidden,
        group: whole_in(&thing.key).and_then(|id| {
            let own = drawing.own.iter().find(|own| own.id == id);
            own?.group
        }),
        is_written: matches!(
            thing.kind,
            ThingKind::OwnText | ThingKind::OwnNote | ThingKind::OwnSign
        ),
    });
    let views = sheet.views.iter();
    let views = views.filter(|view| !is_hidden(sheet, &view.key));
    let views = views.map(|view| DrawnView {
        key: view.key.clone(),
        name: view.name.clone(),
        scale: view.scale,
        low: view.low.to_array(),
        high: view.high.to_array(),
        origin: view.origin.to_array(),
        right: view.right.to_array(),
        up: view.up.to_array(),
        pieces: view
            .pieces
            .iter()
            .map(|own| DrawnPiece {
                from: own.from,
                to: own.to,
                at: own.at,
            })
            .collect(),
        circles: circles_in(view, seen.0),
        guides: guides_in(view, (seen.0, model)),
        openings: openings_in(view, (seen.0, model)),
        shows: told(&view.key, drawing, seen, doc),
    });
    DrawnSheet {
        revision: 0,
        size: sheet.size.to_array(),
        fills: shades.chain(areas).chain(fills).collect(),
        lines: lines.collect(),
        texts: texts.collect(),
        images: images.collect(),
        things: things.collect(),
        views: views.collect(),
        notices: Vec::new(),
    }
}

/// Whether the views of two states of a plan have the same scales and the same ones are to be seen.
fn has_scales_of(old: &Drawing, now: &Drawing) -> bool {
    old.scale == now.scale && old.views == now.views && old.changes == now.changes
}
