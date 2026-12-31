//! What the plans of sets come to in one state of the drawing: which sheet has which number, which of them show nothing
//! any more, and what a set for a permit does not show yet.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::{Message, PlanSetView};
use frato_drawing::{PermitSheet, SheetHead, WholePlan};
use frato_geom::Plane;

use super::super::stored::Drawing;
use super::{PlanSet, is_of, is_same, source_of};
use crate::doc::Doc;
use crate::permit::{Wanted, number_of};
use crate::plan_sheets::{Request, Scope};
use crate::session::Session;

/// What is worked out once for a state of the drawing.
#[derive(Debug, Default)]
pub(in super::super) struct SetsNow {
    /// The plans in sets that show nothing now.
    pub asleep: BTreeSet<u64>,
    /// The plans in sets that show something: which sheet of how many each is.
    places: BTreeMap<u64, [usize; 2]>,
    traces: BTreeMap<u64, Vec<SetTrace>>,
    /// What there is to say of plans that a set does not have, by its number.
    pub missing: BTreeMap<u64, Message>,
}

#[derive(Debug)]
struct SetTrace {
    /// Added cuts already mark the other views on their own sheet.
    local: Option<u64>,
    letter: String,
    plane: Plane,
}

impl SetsNow {
    pub(in super::super) fn traces(&self, set: u64, sheet: u64) -> Vec<(String, Plane)> {
        let marks = self.traces.get(&set).map_or(&[][..], Vec::as_slice);
        // Keep every source until we know whether this sheet draws its own copy.
        marks
            .chunk_by(|a, b| a.letter == b.letter)
            .filter(|copies| !copies.iter().any(|mark| mark.local == Some(sheet)))
            .filter_map(|copies| copies.first())
            .map(|mark| (mark.letter.clone(), mark.plane))
            .collect()
    }
}

/// What stands on the sheet of a plan because of its set, and what there is to say about that.
#[derive(Debug, Clone, Default, PartialEq)]
pub(in super::super) struct Says {
    head: Option<SheetHead>,
    /// Instead of the number of what an ordinary plan shows.
    number: Option<String>,
    pub is_asleep: bool,
    /// What its set does not have. Of several sheets it is said once.
    pub missing: Option<Message>,
}

impl Says {
    pub fn on<'a>(&'a self, whole: WholePlan<'a>) -> WholePlan<'a> {
        match (&self.head, &self.number) {
            (Some(head), _) => whole.headed(head),
            (None, Some(number)) => whole.numbered(number),
            (None, None) => whole,
        }
    }

    /// The number on the sheet, if it is not that of what the plan shows.
    pub fn number(&self) -> Option<&str> {
        let own = self.head.as_ref().map(|head| head.number.as_str());
        own.or(self.number.as_deref())
    }

    /// What is wrong with the sheet and its set.
    pub fn notices(&self, name: &str) -> Vec<Message> {
        let asleep = self.is_asleep.then(|| said_asleep(name));
        asleep.into_iter().chain(self.missing.clone()).collect()
    }
}

pub(in super::super) fn said_asleep(name: &str) -> Message {
    Message::new(
        format!(
            "“{name}” shows nothing any more. The sheet stays in the set, but is neither printed nor counted. planset takes it out."
        ),
        format!(
            "„{name}“ zeigt nichts mehr. Das Blatt bleibt im Plansatz, wird aber nicht gedruckt und nicht mitgezählt. „plansatz“ nimmt es heraus."
        ),
    )
}

/// Says which plans a set for a permit does not have, and how they get there.
fn said_missing(set: &str, wanted: &[Wanted]) -> Option<Message> {
    let first = wanted.first()?;
    let [en, de] = adds_missing(set);
    if let (Some(storey), 1) = (&first.storey, wanted.len()) {
        let note = Message::new(
            format!(
                "The storey {} has no ground plan in this set. {en} adds it.",
                storey.en
            ),
            format!(
                "Das Geschoss {} hat in diesem Plansatz keinen Grundriss. „{de}“ ergänzt ihn.",
                storey.de
            ),
        );
        return Some(note.with_line(en, de));
    }
    let list = |of: fn(&Message) -> &str| {
        let names = wanted.iter().map(|own| of(&own.called));
        names.collect::<Vec<_>>().join(", ")
    };
    let note = Message::new(
        format!(
            "This set does not have: {}. {en} adds it.",
            list(|own| &own.en)
        ),
        format!(
            "In diesem Plansatz fehlt: {}. „{de}“ ergänzt das.",
            list(|own| &own.de)
        ),
    );
    Some(note.with_line(en, de))
}

/// The line that adds what a set for a permit does not have, in English and German.
pub(super) fn adds_missing(set: &str) -> [String; 2] {
    [
        format!("permitplan set={set}"),
        format!("bauantragplan plansatz={set}"),
    ]
}

impl Drawing {
    /// Only a view still on paper can mark a cut. A detail may have inherited the same cut.
    fn set_trace(
        &self,
        source: u64,
        mut request: Request,
        standard: Option<(&str, Plane)>,
        doc: &Doc,
    ) -> Option<SetTrace> {
        let mut views = self.shown_views().filter(|view| !view.is_detail());
        let view = views.find(|view| source_of(&view.id).0 == source)?;
        if self
            .changes
            .get(&view.id)
            .is_some_and(|change| change.hidden)
        {
            return None;
        }
        if let Some((letter, plane)) = standard {
            return Some(SetTrace {
                local: None,
                letter: view.letter.as_deref().unwrap_or(letter).to_owned(),
                plane,
            });
        }
        let letter = view.letter.clone()?;
        let other = view.other_layers(doc);
        let visible = request
            .parts_to_hold(doc)
            .into_iter()
            .any(|id| !view.show.without.contains(&id.0) && !other.contains(&id.0));
        if !visible {
            return None;
        }
        if let Some((at, toward)) = view.cut.as_ref().and_then(|cut| cut.now(&doc.model)) {
            request.cut_at(at, toward);
        }
        Some(SetTrace {
            local: Some(self.id),
            letter,
            plane: request.added_plane()?,
        })
    }

    /// What it shows with those of its views that nobody took off.
    fn requests_shown(&self) -> Vec<(u64, Request)> {
        let all = self.recipes().map(|(source, _)| source);
        let shown = all.filter(|source| {
            let mut own = self.views.iter().filter(|view| is_of(*source, &view.id));
            let all_away = own.clone().next().is_some() && own.all(|view| view.away);
            !all_away
        });
        let shown: Vec<u64> = shown.collect();
        let is_shown = |source: &u64| shown.is_empty() || shown.contains(source);
        let requests = self.recipes().filter(|(source, _)| is_shown(source));
        requests
            .filter_map(|(source, recipe)| Some((source, super::request_in(recipe)?)))
            .collect()
    }
}

impl Session {
    /// The plans of a permit that are asked for in a set and that it does not have, with their places in the order of
    /// the permit. `named` are kinds of plans that somebody asks for: then it is about those only, also about such as were
    /// thrown away.
    pub(super) fn missing_in(&self, set: &PlanSet, named: &[String]) -> Vec<(usize, Wanted)> {
        let plans = set.permit.as_ref();
        let Some(plans) = plans.and_then(|asked| self.permit_plans(asked).ok()) else {
            return Vec::new();
        };
        let all = &self.history.state().drawings;
        let own = set.plans.iter().filter_map(|id| all.get(*id));
        let there: Vec<Request> = own.flat_map(|own| own.permits()).map(|own| own.1).collect();
        let wanted = plans.wanted.into_iter().enumerate();
        let missing = wanted.filter(|(_, own)| {
            let kind = own.kind();
            let is_there = there.iter().any(|one| is_same(one, kind, &own.scope));
            let is_wanted = if named.is_empty() {
                !set.is_without(kind, &own.scope)
            } else {
                named.iter().any(|view| view == kind.view())
            };
            !is_there && is_wanted
        });
        missing.collect()
    }

    fn sets_found(&self) -> SetsNow {
        let drawings = &self.history.state().drawings;
        let mut all = Vec::new();
        for set in drawings.sets() {
            for drawing in set.plans.iter().filter_map(|id| drawings.get(*id)) {
                let requests = drawing.requests_shown();
                // What only a newer version can read is taken for something.
                if !requests.is_empty() {
                    all.push((set.id, drawing, requests));
                }
            }
        }
        let permits = all.iter().flat_map(|(_, _, own)| own).map(|(_, own)| own);
        let permits = self.permits_that_show(permits.filter(|own| own.permit.is_some()));
        let mut permits = permits.into_iter();
        let mut asleep = BTreeSet::new();
        let mut traces: BTreeMap<u64, Vec<SetTrace>> = BTreeMap::new();
        let doc = self.history.state();
        for (set, drawing, requests) in all {
            let mut is_awake = false;
            for (source, request) in requests {
                let permit = request.permit.and_then(|_| permits.next());
                let shown = if let Some(own) = &permit {
                    own.shown
                } else if let Scope::Part(id) = request.scope {
                    self.history.state().has_part_sheet(id)
                } else if let Some(ask) = request.ground {
                    let visible = self.history.state().shown_at(ask.stage);
                    self.has_plan_walls(&visible, &request.scope)
                } else {
                    request.load.is_some() || !self.plan_scope(&request.scope).is_empty()
                };
                is_awake |= shown;
                if shown && request.permit.is_some_and(|ask| ask.kind().wants_marks()) {
                    // An empty entry means a ground plan asked for marks but has no sections.
                    traces.entry(set).or_default();
                }
                let standard = permit.and_then(|own| own.trace);
                if shown && let Some(mark) = drawing.set_trace(source, request, standard, doc) {
                    traces.entry(set).or_default().push(mark);
                }
            }
            if !is_awake {
                asleep.insert(drawing.id);
            }
        }
        let mut missing: BTreeMap<_, _> = drawings
            .sets()
            .iter()
            .filter_map(|set| {
                let wanted = self.missing_in(set, &[]).into_iter();
                let wanted: Vec<Wanted> = wanted.map(|(_, own)| own).collect();
                let said = said_missing(&self.set_typed(set), &wanted);
                Some((set.id, said.or_else(|| self.parts_missing(set))?))
            })
            .collect();
        for (set, marks) in &mut traces {
            // Older files gave out letters per sheet. Never rename a printed section.
            marks.sort_by(|a, b| a.letter.cmp(&b.letter));
            let repeated: BTreeSet<_> = marks
                .chunk_by(|a, b| a.letter == b.letter)
                .filter_map(|group| {
                    let (first, rest) = group.split_first()?;
                    let different = rest.iter().any(|other| {
                        let plane = first.plane;
                        plane.normal().distance(other.plane.normal()) > 1e-9
                            || plane.signed_distance(other.plane.origin()).abs() > 1e-6
                    });
                    different.then(|| first.letter.clone())
                })
                .collect();
            let mut note = if marks.is_empty() {
                Message::new(
                    "The ground plans have no section marks because this set shows no sections.",
                    "Die Grundrisse haben keine Schnittzeichen, weil dieser Plansatz keine Schnitte zeigt.",
                )
            } else if repeated.is_empty() {
                continue;
            } else {
                marks.retain(|mark| !repeated.contains(&mark.letter));
                let letters = repeated.into_iter().collect::<Vec<_>>().join(", ");
                Message::new(
                    format!("Several sections share a letter ({letters}). Their marks are missing on other sheets."),
                    format!("Mehrere Schnitte haben denselben Buchstaben ({letters}). Ihre Zeichen fehlen auf den anderen Blättern."),
                ).warning()
            };
            if let Some(old) = missing.remove(set) {
                note.en.push_str(&format!(" {}", old.en));
                note.de.push_str(&format!(" {}", old.de));
                note.lines = old.lines;
                note.is_warning |= old.is_warning;
                note.next = old.next;
            }
            missing.insert(*set, note);
        }
        let mut places = BTreeMap::new();
        for set in drawings.sets() {
            let shown = set.plans.iter().filter(|own| !asleep.contains(own));
            let count = shown.clone().count();
            places.extend((1..).zip(shown).map(|(at, id)| (*id, [at, count])));
        }
        SetsNow {
            asleep,
            places,
            traces,
            missing,
        }
    }

    pub(in super::super) fn sets_now(&self) -> Arc<SetsNow> {
        if self.history.state().drawings.sets().is_empty() {
            return Arc::default();
        }
        let now = self.history.state_id();
        let mut kept = self.pictures.sets.borrow_mut();
        if let Some((_, own)) = kept.as_ref().filter(|(state, _)| *state == now) {
            return Arc::clone(own);
        }
        let own = Arc::new(self.sets_found());
        *kept = Some((now, Arc::clone(&own)));
        own
    }

    /// Whether a plan of a set shows nothing now.
    pub(crate) fn is_asleep(&self, id: u64) -> bool {
        self.sets_now().asleep.contains(&id)
    }

    /// Which sheet of how many a plan is in its set. None without a set, or if it shows nothing.
    pub(in super::super) fn place_in_set(&self, id: u64) -> Option<[usize; 2]> {
        self.sets_now().places.get(&id).copied()
    }

    /// Why a plan of a set shows nothing now. None if it shows something.
    pub(in super::super) fn why_asleep(&self, drawing: &Drawing) -> Option<Message> {
        if !self.is_asleep(drawing.id) {
            return None;
        }
        let shown = drawing.requests_shown();
        if !shown.iter().all(|(_, own)| own.ground.is_some()) {
            return Some(Message::new(
                "Nothing of what this sheet shows is in the model any more.",
                "Was dieses Blatt zeigt, gibt es im Modell nicht mehr.",
            ));
        }
        Some(Message::new(
            "The storey on this sheet has no walls any more.",
            "Das Geschoss auf diesem Blatt hat keine Wände mehr.",
        ))
    }

    pub(crate) fn plan_set_views(&self) -> Vec<PlanSetView> {
        let now = self.sets_now();
        let sets = self.history.state().drawings.sets().iter();
        let sets = sets.map(|set| PlanSetView {
            id: set.id,
            name: set.name.clone(),
            plans: set.plans.clone(),
            missing: now.missing.get(&set.id).cloned(),
            of_parts: self.history.state().drawings.is_of_parts(set),
        });
        sets.collect()
    }

    pub(in super::super) fn says_of(&self, drawing: &Drawing) -> Says {
        let (now, sets) = (self.sets_now(), &self.history.state().drawings);
        let set = sets.set_of(drawing.id);
        let place = self.place_in_set(drawing.id);
        // A number that somebody gave it is its own.
        let own = drawing.number.clone().filter(|own| !own.is_empty());
        // The timber of the sheet of a single part is found by the number of the part.
        let place_here = place.filter(|_| drawing.part_shown().is_none());
        let number = own.clone().or(place_here.map(number_of));
        let head = drawing.is_permit().then(|| SheetHead {
            number: number.clone().unwrap_or_default(),
            name: drawing.title().to_owned(),
            permit: Some(PermitSheet {
                content: drawing.title().to_owned(),
                number: own.clone().unwrap_or_default(),
                page: place,
            }),
        });
        Says {
            head,
            number: number.filter(|_| own.is_none()),
            is_asleep: now.asleep.contains(&drawing.id),
            // That of a set of parts is said in the list and with a print of all of it.
            missing: set
                .filter(|set| set.permit.is_some() || drawing.is_permit())
                .and_then(|set| now.missing.get(&set.id).cloned()),
        }
    }
}
