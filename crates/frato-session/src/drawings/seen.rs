//! What is asked of the parts for a plan, and what is seen of them. Each source is worked out by itself, so that a view
//! that is new or shown in another way does not have the others worked out again.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};

use frato_command::{CommandError, Message};
use frato_drawing::{
    DrawingError, FastenerGaps, Language, PlanInput, PlanSource, PlanView, SeenPlan, SheetView,
    WholePlan, plan_state,
};
use frato_geom::{DVec2, DVec3, Plane};
use frato_timber::Model;

use super::anchor::{Origins, Scene};
use super::picture::why;
use super::shown::{Dress, dressed};
use super::stored::{prefix, source_of};
use crate::plan_sheets::Request;
use crate::session::Session;
use crate::sheets::kept::Equals;

/// What a source of a plan is asked for, and how its views are shown.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Ask {
    /// 1 for the first one.
    pub source: u64,
    pub request: Request,
    pub dresses: Vec<Dress>,
    /// None outside a set. An empty set of marks replaces both standard cuts.
    pub traces: Option<Vec<(String, Plane)>>,
}

impl Ask {
    /// The only source of a plan that is new.
    pub fn only(request: Request) -> Self {
        Self {
            source: 1,
            request,
            dresses: Vec::new(),
            traces: None,
        }
    }

    fn put_on(&self, input: &PlanInput, bare: &[PlanView]) -> PlanInput {
        let parts: BTreeSet<u64> = input.parts.iter().map(|part| part.id).collect();
        let mut views = dressed(bare, &self.dresses, &parts);
        if let Some(traces) = &self.traces {
            for view in &mut views {
                view.traces.clone_from(traces);
            }
        }
        PlanInput {
            views,
            ..input.clone()
        }
    }
}

/// What a plan is drawn from of whose parts nothing is left: its title block.
fn bare_input(request: &Request) -> PlanInput {
    PlanInput {
        number: request.number.clone(),
        name: request.name.clone(),
        without_list: true,
        ..PlanInput::default()
    }
}

/// The state of what a plan shows, as a print keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Print {
    pub whole: String,
    /// That of the parts alone, by the numbers of the sources, and under [`HEAD`] what the title block says of its own.
    pub parts: BTreeMap<String, String>,
}

/// Stands in the place of the number of a source for the title block: another name is no change of the parts.
pub(super) const HEAD: &str = "head";

impl Print {
    /// `head` is what the title block says that somebody can write there.
    fn of<'a>(
        inputs: impl Iterator<Item = (u64, &'a PlanInput)> + Clone,
        head: Option<&'a PlanInput>,
    ) -> Self {
        let parts = inputs.clone().map(|(source, input)| {
            let own = PlanInput {
                views: Vec::new(),
                ..input.clone()
            };
            (source.to_string(), own.fingerprint())
        });
        let head = head.map(|own| (HEAD.to_owned(), own.fingerprint()));
        Self {
            parts: parts.chain(head).collect(),
            whole: plan_state(inputs.map(|(_, input)| input)),
        }
    }
}

/// What is seen of one source.
pub(super) struct One {
    ask: Ask,
    prefix: String,
    /// Its views before anybody set something for them.
    bare: Vec<PlanView>,
    input: Arc<PlanInput>,
    plan: SeenPlan,
    /// Nothing of it is left to see.
    is_blank: bool,
    notes: Vec<Message>,
    /// Which joint made which hole.
    origins: Arc<Origins>,
}

/// What a source is drawn from, what there is to say about it, and which joint made which hole of its parts.
pub(super) type Found = (PlanInput, Vec<Message>, Origins);

/// What is seen of the parts of a plan.
pub(super) struct Seen {
    first: Arc<One>,
    further: Vec<Arc<One>>,
    /// What there is to say about the parts.
    pub notes: Vec<Message>,
    /// See [`Seen::zero`].
    zero: OnceLock<Option<f64>>,
}

/// How one source is to be found out.
enum Step {
    Known(Arc<One>),
    /// The same parts from the same sides, but shown in another way.
    Anew(Arc<One>, Ask),
    New(Ask, Box<Found>),
}

/// All that has to be done for a plan. It needs the drawing no more.
pub(super) struct Work {
    language: Language,
    steps: Vec<Step>,
}

impl Work {
    /// `known` is what was seen of this plan before, if the parts are still the same. `input` finds out what a source is
    /// drawn from. Without that of the first one the sheet stays, and says why it is empty.
    pub fn new(
        asks: &[Ask],
        language: Language,
        known: Option<&Seen>,
        input: impl Fn(&Request) -> Result<Found, CommandError>,
    ) -> Self {
        let mut steps = Vec::new();
        for ask in asks {
            let old = known.into_iter().flat_map(Seen::all);
            let mut old = old.filter(|own| own.ask.request == ask.request);
            let same = old.clone().find(|own| own.ask == *ask);
            steps.push(match (same, old.next()) {
                (Some(own), _) => Step::Known(Arc::clone(own)),
                (None, Some(own)) => Step::Anew(Arc::clone(own), ask.clone()),
                (None, None) => match input(&ask.request) {
                    Ok(found) => Step::New(ask.clone(), Box::new(found)),
                    Err(error) if ask.source == 1 => {
                        let bare = bare_input(&ask.request);
                        let found = (bare, vec![why(&error)], Origins::default());
                        Step::New(ask.clone(), Box::new(found))
                    }
                    // Its parts are gone. That is said about the view.
                    Err(_) => continue,
                },
            });
        }
        Self { language, steps }
    }

    pub fn done(self, stop: &AtomicBool) -> Result<Seen, DrawingError> {
        let mut all: Vec<Arc<One>> = Vec::new();
        for step in self.steps {
            let (ask, bare, input, (notes, origins), old) = match step {
                Step::Known(own) => {
                    all.push(own);
                    continue;
                }
                Step::Anew(old, ask) => {
                    let input = ask.put_on(&old.input, &old.bare);
                    let known = (old.notes.clone(), Arc::clone(&old.origins));
                    (ask, old.bare.clone(), input, known, Some(old))
                }
                Step::New(ask, found) => {
                    let (mut input, notes, origins) = *found;
                    let bare = std::mem::take(&mut input.views);
                    let input = ask.put_on(&input, &bare);
                    (ask, bare, input, (notes, Arc::new(origins)), None)
                }
            };
            let input = Arc::new(input);
            let beside = old.as_ref().or(all.first());
            let beside = beside.map(|own| &own.plan);
            let plan = SeenPlan::beside(beside, Arc::clone(&input), self.language, stop);
            let (plan, is_blank) = match plan {
                Ok(plan) => (plan, false),
                Err(DrawingError::EmptyView(_) | DrawingError::BadPlan("views" | "parts")) => {
                    (SeenPlan::blank(beside, Arc::clone(&input)), true)
                }
                Err(error) => return Err(error),
            };
            all.push(Arc::new(One {
                prefix: prefix(ask.source),
                ask,
                bare,
                input,
                plan,
                is_blank,
                notes,
                origins,
            }));
        }
        let mut all = all.into_iter();
        let first = all.next().ok_or(DrawingError::BadPlan("views"))?;
        Ok(Seen::of(first, all.collect()))
    }
}

impl Seen {
    /// The one source of a new plan.
    pub fn only(ask: Ask, plan: SeenPlan, (notes, origins): (Vec<Message>, Origins)) -> Self {
        let input = Arc::clone(plan.input());
        let first = One {
            ask,
            prefix: String::new(),
            bare: input.views.clone(),
            input,
            plan,
            is_blank: false,
            notes,
            origins: Arc::new(origins),
        };
        Self::of(Arc::new(first), Vec::new())
    }

    /// The sources of a new sheet that several plans share.
    pub fn several(all: Vec<(Ask, SeenPlan, (Vec<Message>, Origins))>) -> Option<Self> {
        // A newly added storey was laid out before it joined the existing set.
        for (ask, plan, _) in &all {
            if let Some(traces) = &ask.traces
                && plan.input().views.iter().any(|view| view.traces != *traces)
            {
                return None;
            }
        }
        let all = all.into_iter().map(|(ask, plan, (notes, origins))| {
            let input = Arc::clone(plan.input());
            Arc::new(One {
                prefix: prefix(ask.source),
                bare: input.views.clone(),
                ask,
                input,
                plan,
                is_blank: false,
                notes,
                origins: Arc::new(origins),
            })
        });
        let mut all = all;
        let first = all.next()?;
        Some(Self::of(first, all.collect()))
    }

    fn of(first: Arc<One>, further: Vec<Arc<One>>) -> Self {
        let mut notes: Vec<Message> = Vec::new();
        for note in std::iter::once(&first)
            .chain(&further)
            .flat_map(|own| &own.notes)
        {
            if !notes.contains(note) {
                notes.push(note.clone());
            }
        }
        Self {
            first,
            further,
            notes,
            zero: OnceLock::new(),
        }
    }

    /// The height in the world that a sheet of a permit calls ±0.00. On other plans there is none, and heights count from
    /// the zero of the project.
    pub fn zero(&self, session: &Session) -> Option<f64> {
        let is_of_permit = |(_, request): (u64, &Request)| request.permit.is_some();
        *self.zero.get_or_init(|| {
            let is_one = self.requests().any(is_of_permit);
            is_one.then(|| session.permit_zero())
        })
    }

    fn all(&self) -> impl Iterator<Item = &Arc<One>> + Clone {
        std::iter::once(&self.first).chain(&self.further)
    }

    pub fn with<R>(&self, work: impl FnOnce(WholePlan<'_>) -> R) -> R {
        // The first one says what the sheet is about, even if nothing of it is left. The plans of a permit are equals.
        let is_equal = self.first.ask.request.permit.is_some();
        let is_empty = self.all().all(|own| own.is_blank);
        let shown = (self.all())
            .filter(|own| !own.is_blank || (own.ask.source == 1 && (is_empty || !is_equal)));
        let sources = shown.map(|own| PlanSource {
            prefix: &own.prefix,
            seen: &own.plan,
        });
        let sources: Vec<PlanSource<'_>> = sources.collect();
        work(WholePlan::new(&sources))
    }

    pub fn views(&self) -> Vec<(String, String)> {
        self.with(|whole| whole.views())
    }

    pub fn stands(&self) -> Vec<SheetView> {
        self.with(|whole| whole.stands())
    }

    pub fn part_at(&self, view: &SheetView, at: DVec2) -> Option<u64> {
        self.with(|whole| whole.part_at(view, at)).ok().flatten()
    }

    /// What of the fasteners no view says.
    pub fn fastener_gaps(&self) -> FastenerGaps {
        self.with(|whole| whole.fastener_gaps())
    }

    /// The source of a view, and what the view is called there. Of a view that nobody knows it is the first one, which
    /// does not have it either.
    fn of_view<'a>(&'a self, view: &'a str) -> (&'a One, &'a str) {
        let (source, key) = source_of(view);
        match self.all().find(|own| own.ask.source == source) {
            Some(own) => (own, key),
            None => (&self.first, view),
        }
    }

    /// What the points of a view are looked for in.
    pub fn scene<'a>(&'a self, view: &'a str, model: &'a Model) -> Scene<'a> {
        let (own, view) = self.of_view(view);
        Scene {
            model,
            plan: &own.plan,
            origins: &own.origins,
            view,
        }
    }

    /// What is seen in a view, and what the view is called there.
    pub fn plan_of<'a>(&'a self, view: &'a str) -> (&'a SeenPlan, &'a str) {
        let (own, view) = self.of_view(view);
        (&own.plan, view)
    }

    /// The keys of the views that show something, and where right and up in them go in the world.
    pub fn planes(&self) -> Vec<(String, DVec3, DVec3)> {
        let all = self.all().flat_map(|own| {
            let views = own.plan.planes().into_iter();
            views.map(|(key, right, up)| (format!("{}{key}", own.prefix), right, up))
        });
        all.collect()
    }

    /// The parts that the sheet of a part is for.
    pub fn equals(&self) -> Option<&Equals> {
        self.first.origins.equals.as_ref()
    }

    /// The parts of the source that a view is from.
    pub fn parts_of<'a>(&'a self, view: &'a str) -> impl Iterator<Item = u64> + 'a {
        let (own, _) = self.of_view(view);
        own.input.parts.iter().map(|part| part.id)
    }

    /// What the title block and the part list are about.
    pub fn input(&self) -> &PlanInput {
        &self.first.input
    }

    /// The parts of the source with this number.
    pub fn input_of(&self, source: u64) -> Option<&PlanInput> {
        let own = self.all().find(|own| own.ask.source == source);
        own.map(|own| own.input.as_ref())
    }

    /// What of the walls the source with this number is made of, as the parameter `layers` calls it.
    pub fn layers_of(&self, source: u64) -> Option<&'static str> {
        let own = self.all().find(|own| own.ask.source == source);
        own.map(|own| own.ask.request.layers_key())
    }

    /// The letters that the sections of the first source have by themselves.
    pub fn letters(&self) -> Vec<(String, String)> {
        self.first.plan.letters()
    }

    pub fn print(&self, head: Option<&PlanInput>) -> Print {
        let all = self.all();
        Print::of(all.map(|own| (own.ask.source, own.input.as_ref())), head)
    }

    /// What the sources are asked for, by their numbers.
    pub fn requests(&self) -> impl Iterator<Item = (u64, &Request)> {
        self.all().map(|own| (own.ask.source, &own.ask.request))
    }
}

/// The state that a plan would have now. It can be told without the solids.
pub(super) fn state_of(
    asks: &[Ask],
    head: Option<&PlanInput>,
    input: impl Fn(&Request) -> Result<(PlanInput, Vec<Message>), CommandError>,
) -> Print {
    let mut inputs = Vec::new();
    for ask in asks {
        match input(&ask.request) {
            Ok((input, _)) => inputs.push((ask.source, ask.put_on(&input, &input.views))),
            Err(_) if ask.source == 1 => inputs.push((1, bare_input(&ask.request))),
            Err(_) => {}
        }
    }
    Print::of(inputs.iter().map(|(source, input)| (*source, input)), head)
}
