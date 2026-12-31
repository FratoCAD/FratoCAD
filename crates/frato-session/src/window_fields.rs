//! Windows between timbers that somebody drew into an opening. A post makes two fields of it, and each takes a window of
//! its own. Which fields there are is worked out in `frato-wall`. Specification: `docs/specs/window.md`, section 5.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message, number};
use frato_wall::{Fields, Opening, OpeningId, OpeningKind, Wall, opening_fields};
use frato_window::{Installation, Opens};

use crate::constructions::named;
use crate::opening_numbers::window_number;
use crate::recipe::{Planned, Plans, Recipe};
use crate::roof_plan::is_word;
use crate::wall_plan::WallPlan;
use crate::walls::plans_of;
use crate::window_plan::{Hold, Spot, WindowPlan, host_of, kind_of};
use crate::windows::windows_of;

/// Fields are equally wide if they differ by less.
const SAME: f64 = 0.1;

/// Where there is room for windows in an opening.
pub(crate) struct Places {
    pub wall: Wall,
    pub opening: OpeningId,
    /// The whole opening, or the fields between the timbers, each like an opening of its own.
    pub all: Vec<Opening>,
    /// Drawn timbers stand in the opening, so its windows have the size of what these leave free.
    pub is_shared: bool,
    /// The height at which the opening of a door begins; none for a window.
    floor: Option<f64>,
    fields: Fields,
}

/// The places in an opening of this wall plan, before one of them gets the leaf of a door.
pub(crate) fn places_in(plan: &WallPlan, opening: &Opening) -> Option<Places> {
    let fields = opening_fields(&plan.set, opening.id)?;
    let is_shared = !fields.between.is_empty() || fields.in_way.is_some();
    let all = fields.all.iter().map(|field| Opening {
        kind: OpeningKind::Window,
        position: field.position,
        sill: field.sill,
        width: field.width,
        height: field.height,
        ..opening.clone()
    });
    Some(Places {
        wall: plan.wall(opening.wall.0)?.clone(),
        opening: opening.id,
        all: if is_shared {
            all.collect()
        } else {
            vec![opening.clone()]
        },
        is_shared,
        floor: (opening.kind == OpeningKind::Door).then_some(opening.sill),
        fields,
    })
}

fn find(plans: &Plans, id: u32) -> Option<Places> {
    plans_of(plans).find_map(|(_, plan)| {
        let mut openings = plan.set.openings.iter();
        places_in(plan, openings.find(|own| own.id.0 == id)?)
    })
}

pub(crate) fn places_of(plans: &Plans, id: u32) -> Option<Places> {
    let mut places = find(plans, id)?;
    let here = windows_of(plans).filter(|window| window.opening == Some(id));
    let mut taken = BTreeMap::new();
    for window in here {
        *taken.entry(window.field).or_default() |= window.is_door();
    }
    places.give_leaf(|field| taken.get(&field).copied());
    Some(places)
}

/// What is in a field after a change.
#[derive(Clone, Copy, PartialEq)]
enum Stand {
    /// Somebody took the window out, or never wanted one.
    Empty,
    /// There was no such field before.
    New,
    /// The window of this number.
    Window(u32),
}

/// The places of an opening after a change, and what stands in each.
pub(crate) struct Layout {
    pub places: Places,
    stands: Vec<Stand>,
    /// Where the fields that were there before are now.
    pub now: BTreeMap<u32, u32>,
}

/// Every window stays between its timbers, see `Fields::followed`. After that the leaf of a door changes places with what is
/// in the field that has to have it now; without such a field there is none.
fn arrange(mut places: Places, before: Option<&Places>, windows: &[&WindowPlan]) -> Layout {
    let stands_in = |field: u32| {
        let own = windows.iter().find(|window| window.field == field);
        own.map(|window| Stand::Window(window.number))
    };
    let known = before.map_or(&places.fields, |before| &before.fields);
    let now = known.followed(&places.fields, |field| stands_in(field).is_some());
    let from = |to: u32| now.iter().find(|(_, own)| **own == to);
    let stands = (0..).zip(&places.all).map(|(to, _)| match from(to) {
        Some((from, _)) => stands_in(*from).unwrap_or(Stand::Empty),
        None => Stand::New,
    });
    let mut stands: Vec<Stand> = stands.collect();
    let door = windows.iter().find(|window| window.is_door());
    let door = door.map(|window| Stand::Window(window.number));
    places.give_leaf(|field| {
        let own = stands.get(usize::try_from(field).ok()?)?;
        matches!(own, Stand::Window(_)).then_some(Some(*own) == door)
    });
    if let Some(door) = door.filter(|_| places.floor.is_some()) {
        let leaf = places.leaf();
        let other = leaf.and_then(|leaf| Some(std::mem::replace(stands.get_mut(leaf)?, door)));
        let mut was = (0..).zip(&mut stands);
        if let Some((_, own)) = was.find(|(at, own)| **own == door && Some(*at) != leaf) {
            *own = other.unwrap_or(Stand::Empty);
        }
    }
    Layout {
        places,
        stands,
        now,
    }
}

/// The places of an opening as it is in these plans, and which of them have no window. `before` are the plans before the
/// opening was changed.
pub(crate) fn free(plans: &Plans, before: &Plans, id: u32) -> Option<(Places, Vec<usize>)> {
    let here = windows_of(plans).filter(|window| window.opening == Some(id));
    let here: Vec<&WindowPlan> = here.collect();
    let Layout { places, stands, .. } = arrange(find(plans, id)?, find(before, id).as_ref(), &here);
    let free = (0..)
        .zip(stands)
        .filter(|(_, own)| !matches!(own, Stand::Window(_)));
    Some((places, free.map(|(at, _)| at).collect()))
}

impl Places {
    /// The place in which a window stands.
    pub fn of(&self, window: &WindowPlan) -> Option<&Opening> {
        self.all.get(usize::try_from(window.field).ok()?)
    }

    /// The field that has the leaf, if this is the opening of a door.
    fn leaf(&self) -> Option<usize> {
        let mut all = self.all.iter();
        all.position(|place| place.kind == OpeningKind::Door)
    }

    /// In a door opening one field has the leaf: the widest of those that begin at the floor or on a threshold. Of equally
    /// wide ones it is the one that has it already, or else one without a window. `taken` says which fields have a window, and
    /// whether that is a door.
    fn give_leaf(&mut self, taken: impl Fn(u32) -> Option<bool>) {
        if self.floor.is_none() || !self.is_shared {
            return;
        }
        let low = || {
            let all = (0..).zip(&self.fields.all);
            all.filter(|(_, field)| field.is_low)
        };
        let widest = low().map(|(_, field)| field.width).fold(0.0, f64::max);
        let widest = low().filter(|(_, field)| field.width > widest - SAME);
        let leaf = widest.min_by_key(|(at, _)| match taken(*at) {
            Some(true) => 0,
            None => 1,
            Some(false) => 2,
        });
        let leaf = leaf.and_then(|(at, _)| usize::try_from(at).ok());
        if let Some(place) = leaf.and_then(|at| self.all.get_mut(at)) {
            place.kind = OpeningKind::Door;
        }
    }

    /// Whether this place is beside the leaf of a door, down to the floor.
    pub fn is_beside_leaf(&self, place: &Opening) -> bool {
        place.kind == OpeningKind::Window
            && self.floor.is_some_and(|floor| place.sill <= floor + 1.0)
    }

    /// Why no window can be here. It does not say which opening, for that may be one that does not come to be.
    pub fn refusal(&self) -> Option<Message> {
        if let Some(name) = &self.fields.in_way {
            return Some(Message::new(
                format!(
                    "“{name}” stands in the middle of the opening, where a window would be. In the detail, draw it from one edge to the other, so that there is a window on each side, or beside the opening."
                ),
                format!(
                    "„{name}“ steht mitten in der Öffnung, wo ein Fenster wäre. Zeichne das Holz im Detail von einer Kante bis zur anderen, dann kommt auf jede Seite ein Fenster, oder neben die Öffnung."
                ),
            ));
        }
        self.all.is_empty().then(|| {
            let (en, de) = self.narrow();
            Message::new(
                format!("The timbers in the opening leave no room for a window: {en}."),
                format!("Die Hölzer in der Öffnung lassen keinen Platz für ein Fenster: {de}."),
            )
        })
    }

    /// The sizes of what the timbers leave free, but no window fits into.
    fn narrow(&self) -> (String, String) {
        let sizes = |language| {
            let size = move |size: f64| {
                let digits = usize::from((size - size.round()).abs() >= 0.05);
                number(size, digits, language)
            };
            let all = self.fields.narrow.iter();
            all.map(move |own| format!("{} × {}", size(own.width), size(own.height)))
        };
        let both = sizes(Language::English).zip(sizes(Language::German));
        let both: Vec<(String, String)> = both.collect();
        named(both.into_iter())
    }

    /// Says why there are several windows in one opening, and what of it stays open.
    pub fn say_divided(&self, plans: &Plans) -> Vec<Message> {
        self.say_fields(plans)
            .into_iter()
            .chain(self.say_narrow())
            .collect()
    }

    fn say_narrow(&self) -> Option<Message> {
        let id = self.opening.0;
        let (en, de) = self.narrow();
        match self.fields.narrow.len() {
            0 => None,
            1 => Some(Message::new(
                format!(
                    "In opening {id} a field of {en} stays open, it is too small for a window."
                ),
                format!(
                    "In der Öffnung {id} bleibt ein Feld von {de} offen, es ist zu klein für ein Fenster."
                ),
            )),
            _ => Some(Message::new(
                format!(
                    "In opening {id} fields of {en} stay open, they are too small for a window."
                ),
                format!(
                    "In der Öffnung {id} bleiben Felder von {de} offen, sie sind zu klein für ein Fenster."
                ),
            )),
        }
    }

    fn say_fields(&self, plans: &Plans) -> Option<Message> {
        if self.all.len() < 2 {
            return None;
        }
        let here = windows_of(plans).filter(|window| window.opening == Some(self.opening.0));
        let mut here: Vec<&WindowPlan> = here.collect();
        here.sort_by_key(|window| (window.field, window.number));
        let titles = here.iter().map(|window| {
            let title = |language| window.title(language);
            (title(Language::English), title(Language::German))
        });
        let (en, de) = named(titles);
        let timbers = self.fields.between.iter();
        let timbers = timbers.map(|name| (format!("“{name}”"), format!("„{name}“")));
        let (by, von) = named(timbers);
        let (id, count) = (self.opening.0, self.all.len());
        Some(Message::new(
            format!("Opening {id} is divided into {count} fields by {by}: {en}."),
            format!("Die Öffnung {id} ist durch {von} in {count} Felder geteilt: {de}."),
        ))
    }
}

/// Names the opening that a reason is about.
pub(crate) fn at_opening(id: u32, reason: &Message) -> Message {
    Message::new(
        format!("Opening {id}: {}", reason.en),
        format!("Öffnung {id}: {}", reason.de),
    )
}

/// Makes a door of what goes into the widest field. What it is already stays. The kind follows with the size.
fn become_leaf(window: &mut WindowPlan) {
    if !window.is_door() {
        window.rules.gaps.bottom = None;
        if window.unit.opens == Opens::Fixed {
            window.unit.opens = Opens::Turn;
        }
    }
}

/// Light goes through the fields beside the leaf and over it: a window with one pane that does not open.
fn become_pane(window: &mut WindowPlan) {
    if window.is_door() {
        window.rules = rules_in(OpeningKind::Door, false, &window.rules);
    }
    window.unit.opens = Opens::Fixed;
    window.unit.leaves = 1;
    // It is that of the door.
    window.unit.threshold = None;
}

/// The rules for a door as a window beside it has them: its gap below is not that of a door, which has none.
pub(crate) fn rules_in(kind: OpeningKind, is_door: bool, rules: &Installation) -> Installation {
    let mut rules = rules.clone();
    if kind == OpeningKind::Door && !is_door {
        rules.gaps.bottom = None;
    }
    rules
}

/// Puts windows like this one into places of its opening. `finish` sees each with its size. The answer is their numbers.
pub(crate) fn fill(
    plans: &mut Plans,
    model: &WindowPlan,
    places: &Places,
    wanted: &[usize],
    finish: impl Fn(&mut WindowPlan),
) -> Result<Vec<u32>, Message> {
    if let Some(reason) = places.refusal() {
        return Err(reason);
    }
    let leaf = places.leaf();
    // The first one has the name as it is, or the leaf, unless there is a window of this name already.
    let first = (model.number == 0).then_some(leaf.unwrap_or(0));
    let mut numbers = Vec::with_capacity(wanted.len());
    for &at in wanted {
        let Some(place) = places.all.get(at) else {
            continue;
        };
        let mut window = WindowPlan {
            number: 0,
            opening: Some(places.opening.0),
            field: u32::try_from(at).unwrap_or(u32::MAX),
            hold: Hold::Opening,
            host: host_of(&places.wall, place),
            spot: Spot::of(&places.wall, place),
            ..model.clone()
        };
        let own_name = format!("{} {}", model.name, at + 1);
        if first != Some(at) && !model.name.is_empty() && is_word(&own_name) {
            window.name = own_name;
        }
        if leaf == Some(at) {
            become_leaf(&mut window);
        } else if places.floor.is_some() {
            become_pane(&mut window);
        }
        window.unit.kind = kind_of(place);
        let size = frato_window::frame_for(&window.unit, &window.rules, &window.host);
        let size = size.map_err(|error| window.refusal(&error))?;
        [window.unit.width, window.unit.height] = size;
        finish(&mut window);
        window.output()?;
        window.number = window_number(plans, window.opening);
        let next = plans.next_id();
        let name = window.title(window.language);
        numbers.push(window.number);
        let recipe = Recipe::Window(Box::new(window));
        plans.insert(next, Planned { name, recipe });
    }
    Ok(numbers)
}

/// Shares out the windows of all openings after a change: each stays between its timbers, new fields get windows like the
/// first one, and a window whose field is gone goes too. `known` are the openings as they were, and `was` are the windows as
/// they were, by their numbers. The answer is
/// how every opening is laid out now.
pub(crate) fn share_out(
    plans: &mut Plans,
    known: &BTreeMap<u32, Places>,
    was: &BTreeMap<u32, &WindowPlan>,
    notes: &mut Vec<Message>,
) -> Result<BTreeMap<u32, Layout>, Message> {
    let openings = plans_of(plans).flat_map(|(_, plan)| &plan.set.openings);
    let openings: Vec<u32> = openings.map(|opening| opening.id.0).collect();
    let mut layouts = BTreeMap::new();
    // These leave last, so that no new window gets one of their numbers.
    let mut gone = Vec::new();
    for opening in openings {
        let Some(places) = find(plans, opening) else {
            continue;
        };
        let before = known.get(&opening);
        let is_here = |window: &WindowPlan| window.opening == Some(opening);
        // A copy, or one that was put in just now, has its field already.
        let is_old = |window: &WindowPlan| {
            is_here(window) && (before.is_none() || was.contains_key(&window.number))
        };
        let own: Vec<&WindowPlan> = windows_of(plans).filter(|own| is_old(own)).collect();
        // Without any field that is large enough the windows go.
        if !own.is_empty()
            && !places.all.is_empty()
            && let Some(reason) = places.refusal()
        {
            return Err(at_opening(opening, &reason));
        }
        let layout = arrange(places, before, &own);
        let Layout { places, stands, .. } = &layout;
        let is_narrower = before.is_some_and(|before| before.fields.is_narrower(&places.fields));
        let is_narrower = is_narrower && !own.is_empty();
        let is_free = |at: usize| {
            let mut all = windows_of(plans).filter(|window| is_here(window) && !is_old(window));
            all.all(|window| usize::try_from(window.field) != Ok(at))
        };
        let new = stands.iter().enumerate();
        let new = new.filter(|(at, own)| **own == Stand::New && is_free(*at));
        let new: Vec<usize> = new.map(|(at, _)| at).collect();
        let own: BTreeSet<u32> = own.iter().map(|window| window.number).collect();
        let mut titles = Vec::new();
        for (id, plan) in plans.iter_mut() {
            let Recipe::Window(window) = &mut plan.recipe else {
                continue;
            };
            if !is_here(window) || !own.contains(&window.number) {
                continue;
            }
            let mut all = (0..).zip(stands);
            let stand = all.find(|(_, own)| **own == Stand::Window(window.number));
            let Some((field, _)) = stand else {
                let title = |language| window.title(language);
                titles.push((title(Language::English), title(Language::German)));
                window.opening = None;
                gone.push(*id);
                continue;
            };
            window.field = field;
            let place = places.of(window);
            if place.is_some_and(|place| place.kind == OpeningKind::Door) {
                become_leaf(window);
            }
        }
        if !titles.is_empty() {
            let (en, de) = named(titles.into_iter());
            notes.push(Message::new(
                format!("Opening {opening} no longer has room for everything. Gone: {en}."),
                format!(
                    "In der Öffnung {opening} ist nicht mehr für alles Platz. Weggefallen: {de}."
                ),
            ));
        }
        let left = windows_of(plans).filter(|own| is_here(own) && is_old(own));
        let model = left.min_by_key(|window| window.field).cloned();
        if let Some(model) = model.filter(|_| !new.is_empty()) {
            let made = fill(plans, &model, places, &new, |_| {});
            made.map_err(|reason| at_opening(opening, &reason))?;
            notes.extend(places.say_divided(plans));
        } else if is_narrower {
            notes.extend(places.say_narrow());
        }
        layouts.insert(opening, layout);
    }
    plans.retain(|id, _| !gone.contains(id));
    Ok(layouts)
}
