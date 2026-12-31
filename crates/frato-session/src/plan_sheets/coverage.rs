//! What the plans of a drawing leave out or no longer show as it is: storeys, elements, roofs, changed parts.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{CommandError, Message, plural};
use frato_drawing::Sheet;
use frato_timber::ElementId;

use super::boards::Laid;
use super::drawing_list::State;
use super::layout::SetKind;
use super::printing::Item;
use super::{Layers, PrintedPlan, Request, Scope};
use crate::doc::{Doc, PRODUCTION};
use crate::element_numbers::{in_order, in_short};
use crate::elements::BuiltElement;
use crate::permit::Shared;
use crate::recipe::Recipe;
use crate::session::Session;
use crate::specs::t;
use crate::storey_names::{Levels, storeys};

pub(super) fn plan_name(name: &str, german: bool, assembly: bool) -> String {
    match (name.trim(), german, assembly) {
        ("", true, true) => "Baugruppe",
        ("", false, true) => "Assembly",
        ("", true, false) => "Wand",
        ("", false, false) => "Wall",
        (name, ..) => name,
    }
    .to_owned()
}

impl Session {
    /// The plans of what is in no storey where others are: one for each roof or other construction, and one for the
    /// rest. A roof is no part of the storey under it, so it does not go onto the plan of that. With a word on it.
    pub(super) fn plans_without_storey(&self, german: bool) -> (Vec<Item>, Option<Message>) {
        let doc = self.history.state();
        let apart = without_storey(doc);
        let own = doc.constructions.iter().filter(|c| apart.contains(&c.id));
        let own = own.map(|c| {
            let key = format!("construction {}", c.id);
            let letter = if german { "K" } else { "C" };
            (
                key,
                plan_name(&c.name, german, false),
                Scope::Construction(c.id),
                letter,
                c.id,
            )
        });
        let rest = if german {
            "Ohne Geschoss"
        } else {
            "In no storey"
        };
        let rest = (
            "no storey".to_owned(),
            rest.to_owned(),
            Scope::NoStorey,
            "S",
            0,
        );
        let items: Vec<Item> = own
            .chain([rest])
            .filter(|(_, _, scope, ..)| !self.plan_scope(scope).is_empty())
            .map(|(key, name, scope, letter, at)| {
                let number = self.numbers_on(&scope, letter, at);
                (key, name, number, scope)
            })
            .collect();
        let note = (!items.is_empty()).then(|| self.said_without_storey(true));
        (items, note.flatten())
    }

    /// How many walls are in no storey. Those over a storey with a name count only if every storey gets sheets of its own.
    pub(crate) fn walls_without_storey(&self, on_sheets: bool) -> usize {
        let doc = self.history.state();
        let levels = Levels::of(doc);
        let nameless = if on_sheets {
            BTreeSet::new()
        } else {
            levels.nameless(doc)
        };
        let sets = doc.constructions.iter().filter_map(|c| match &c.recipe {
            Recipe::Walls(plan) => Some(&plan.set.walls),
            _ => None,
        });
        let own = sets
            .flatten()
            .filter(|wall| wall.storey.is_empty() && !nameless.contains(&levels.of_wall(wall)));
        own.count()
    }

    /// Says what is in no storey although others are, for the plans that go by storeys: how many walls, and which other
    /// parts. `on_sheets`: it gets sheets of its own; otherwise it is on none.
    pub(crate) fn said_without_storey(&self, on_sheets: bool) -> Option<Message> {
        let doc = self.history.state();
        let mut names = Vec::new();
        let walls = self.walls_without_storey(on_sheets);
        // Over a storey with a name they have a ground plan of their own.
        let levels = Levels::of(doc);
        let nameless = if on_sheets {
            BTreeSet::new()
        } else {
            levels.nameless(doc)
        };
        for c in doc.constructions.iter() {
            match &c.recipe {
                // A window goes with its wall; stairs, railings and floors are on the ground plan of the walls they belong to.
                Recipe::Walls(_) | Recipe::Window(_) => {}
                Recipe::Floor(_)
                | Recipe::Stair(_)
                | Recipe::Canopy(_)
                | Recipe::Railing(_)
                | Recipe::Timberwall(_)
                    if !on_sheets => {}
                recipe if recipe.storeys().is_empty() => names.push(c.name.clone()),
                _ => {}
            }
        }
        let owners = doc.constructions.owners();
        let loose = self.plan_scope(&Scope::NoStorey);
        let loose = loose.iter().filter(|id| !owners.contains_key(id));
        let is_shown = |id: &&ElementId| {
            let element = doc.model.element(**id);
            element.is_some_and(|element| nameless.contains(&levels.place(**id, element)))
        };
        let loose = loose.filter(|id| !is_shown(id)).count();
        let list = |wall: (&str, &str), part: (&str, &str)| {
            let count = |count: usize, (one, many): (&str, &str)| {
                (count > 0).then(|| format!("{count} {}", plural(count, one, many)))
            };
            let all = count(walls, wall).into_iter().chain(names.iter().cloned());
            let all: Vec<String> = all.chain(count(loose, part)).collect();
            all.join(", ")
        };
        let en = list(("wall", "walls"), ("single part", "single parts"));
        let de = list(("Wand", "Wände"), ("einzelnes Teil", "einzelne Teile"));
        let why = if on_sheets {
            t(
                "so on a sheet of its own",
                "deshalb auf einem eigenen Blatt",
            )
        } else {
            t("so on no ground plan", "deshalb auf keinem Grundriss")
        };
        (!en.is_empty()).then(|| {
            Message::new(
                format!(
                    "In no storey, {}: {en}. The command storey gives it one.",
                    why.en
                ),
                format!(
                    "In keinem Geschoss, {}: {de}. Der Befehl „geschoss“ ordnet es zu.",
                    why.de
                ),
            )
        })
    }

    /// A plan of the framing is followed by one of the layers of the same walls, if they have any.
    pub(super) fn with_layer_plans(
        &self,
        requests: Vec<(String, Request)>,
        layers: Layers,
        german: bool,
    ) -> Vec<(String, Request)> {
        if !matches!(layers, Layers::Framing | Layers::Cladding) {
            return requests;
        }
        let mut all = Vec::with_capacity(requests.len());
        let shared = Shared::new(false);
        for (key, request) in requests {
            let kind = self.plan_input(&request, &shared).map(|(_, _, kind)| kind);
            // Only a wall, a floor or a piece of a roof has layers worth a plan; the overview of a house leaves them out.
            let layered = match kind {
                Ok(SetKind::Wall | SetKind::Floor | SetKind::Slope) => true,
                // A frame drawn by hand with boards on it.
                Ok(SetKind::Truss) => {
                    let is_chosen = matches!(request.scope, Scope::Ids(_));
                    !is_chosen && self.has_laid_boards(&self.plan_scope(&request.scope))
                }
                _ => false,
            };
            if layers == Layers::Framing {
                all.push((key.clone(), request.clone()));
            }
            if !layered {
                continue;
            }
            for (side, word) in [(Layers::Outside, "outside"), (Layers::Inside, "inside")] {
                let word = match (side, matches!(kind, Ok(SetKind::Floor)), german) {
                    (Layers::Outside, true, true) => "Oberseite",
                    (_, true, true) => "Unterseite",
                    (Layers::Outside, true, false) => "top",
                    (_, true, false) => "underside",
                    (Layers::Outside, false, true) => "Außenseite",
                    (_, false, true) => "Innenseite",
                    _ => word,
                };
                let own = Request {
                    layers: side,
                    name: format!("{} {word}", request.name),
                    ..request.clone()
                };
                if self.plan_input(&own, &shared).is_ok() {
                    all.push((format!("{key} {word}"), own));
                }
            }
        }
        all
    }

    /// The layers of boards laid one by one, as the drawing is now.
    pub(super) fn laid_now(&self) -> Vec<Laid> {
        let plan = self.with_engine(|engine| {
            engine.wait_for_parts();
            engine.plan().cloned()
        });
        let laid = plan.flatten().map(|plan| self.laid_boards(&plan));
        laid.unwrap_or_default()
    }

    /// Whether boards laid one by one as a layer are among these parts.
    fn has_laid_boards(&self, parts: &BTreeSet<ElementId>) -> bool {
        let laid = self.laid_now();
        let mut boards = laid.iter().flat_map(|layer| &layer.boards);
        boards.any(|id| parts.contains(id))
    }

    /// Says which timbers one sees on a sheet without any dimension that places them, and in which views.
    pub(crate) fn said_placeless(&self, sheet: &Sheet) -> Option<Message> {
        const MOST: usize = 5;
        let ids: BTreeSet<u64> = sheet
            .placeless
            .iter()
            .flat_map(|own| &own.1)
            .copied()
            .collect();
        if ids.is_empty() {
            return None;
        }
        let model = &self.history.state().model;
        let names = ids.iter().take(MOST).map(|id| model.called(ElementId(*id)));
        let mut names: Vec<String> = names.collect();
        names.extend((ids.len() > MOST).then(|| "…".to_owned()));
        let names = names.join(", ");
        let views = |open: char, close: char| {
            let own = sheet.placeless.iter();
            let own = own.map(|(name, _)| format!("{open}{name}{close}"));
            own.collect::<Vec<_>>().join(", ")
        };
        let count = ids.len();
        Some(Message::new(
            format!(
                "{count} single {} no dimension in {}: {names}. The command measure shows where {}.",
                plural(count, "part has", "parts have"),
                views('“', '”'),
                plural(count, "it is", "they are"),
            ),
            format!(
                "{count} {} in {} kein Maß: {names}. Der Befehl „messen“ zeigt die Lage.",
                plural(count, "einzelnes Teil hat", "einzelne Teile haben"),
                views('„', '“'),
            ),
        ))
    }

    /// What every element that is an assembly is called: somebody may have given that another name.
    pub(crate) fn element_names(&self) -> BTreeMap<String, String> {
        self.history.state().element_names()
    }

    /// The number and the name of the element that each part is in, also of what somebody put into its assembly.
    pub(crate) fn elements_of_parts(&self) -> HashMap<ElementId, (u32, String)> {
        let doc = self.history.state();
        let names = self.element_names();
        let mut all = HashMap::new();
        let carriers = doc.carriers();
        for piece in self.pieces() {
            let (_, element) = piece;
            let Some(number) = doc.element_numbers.get(&element.key) else {
                continue;
            };
            let name = names.get(&element.key).unwrap_or(&element.name);
            let parts = carriers.parts(piece).into_iter();
            all.extend(parts.map(|part| (part, (number, name.clone()))));
        }
        all
    }

    /// The elements that are whole on a plan, in the order in which they are put up.
    pub(super) fn elements_on(&self, parts: &BTreeSet<ElementId>) -> Vec<(u32, String, bool)> {
        let doc = self.history.state();
        let names = self.element_names();
        let mut own: Vec<&BuiltElement> = Vec::new();
        for (home, element) in self.pieces() {
            let mut keys = element
                .parts
                .iter()
                .filter_map(|key| home.part(key))
                .peekable();
            if keys.peek().is_some() && keys.all(|id| parts.contains(&id)) {
                own.push(element);
            }
        }
        own.sort_by(|a, b| in_order(a, b));
        let own = own.into_iter().filter_map(|element| {
            let number = doc.element_numbers.get(&element.key)?;
            let name = names.get(&element.key).unwrap_or(&element.name);
            Some((number, name.clone(), element.is_carried))
        });
        own.collect()
    }

    /// The number of a plan that is none of an element: beside elements a letter tells it apart.
    pub(super) fn no_element(&self, letter: &str, number: u64) -> String {
        if self.history.state().element_numbers.is_empty() {
            number.to_string()
        } else {
            format!("{letter}{number}")
        }
    }

    /// The same plan of the whole that its parts are, if they are one, with the name and the number of that. Then it goes on
    /// showing the wall or the storey when parts come and go.
    pub(crate) fn plan_of_the_whole(&self, request: Request, is_named: bool) -> Request {
        let Scope::Ids(ids) = &request.scope else {
            // It goes on showing everything, but is called like the one wall that is there.
            let name =
                (request.scope == Scope::All && !is_named).then(|| self.name_of_all(&request));
            return Request {
                name: name.flatten().unwrap_or_else(|| request.name.clone()),
                ..request
            };
        };
        let Some(first) = ids.first().map(|id| ElementId(*id)) else {
            return request;
        };
        let doc = self.history.state();
        let german = request.german;
        let parts = self.plan_scope(&request.scope);
        // The plan of the whole would leave out boards that somebody chose here.
        if request.layers == Layers::Framing && self.has_laid_boards(&parts) {
            return request;
        }
        let is_whole = |scope: &Scope| self.plan_scope(scope) == parts;
        let owners = doc.constructions.owners();
        let home = owners.get(&first).map(|(id, _)| *id);
        let home = home.and_then(|id| doc.constructions.iter().find(|c| c.id == id));
        let construction = home.map(|c| {
            let letter = if german { "K" } else { "C" };
            (Scope::Construction(c.id), c.name.clone(), letter, c.id)
        });
        let names = self.element_names();
        let element = self.element_of(&parts).map(|(_, own)| {
            let name = names.get(&own.key).unwrap_or(&own.name).clone();
            (Scope::Element(own.key.clone()), name, "", 0)
        });
        let assemblies = doc.assemblies.iter().map(|a| {
            let letter = if german { "B" } else { "A" };
            (Scope::Assembly(a.id), a.name.clone(), letter, a.id)
        });
        let own = doc.model.element(first).map(|own| &own.attributes);
        let storeys = (1u64..).zip(storeys(doc)).map(|(at, (name, _))| (at, name));
        let storeys = storeys.filter(|(_, name)| own.is_some_and(|own| own.storey == *name));
        let storeys = storeys.map(|(at, name)| (Scope::Storey(name.clone()), name, "S", at));
        let group = own.map(|own| own.group.trim());
        let group = group.filter(|group| !group.is_empty());
        let group = group.map(|group| (Scope::Group(group.to_owned()), group.to_owned(), "", 0));
        let mut all = construction
            .into_iter()
            .chain(element)
            .chain(assemblies)
            .chain(storeys)
            .chain(group);
        let Some((scope, name, letter, at)) = all.find(|(scope, ..)| is_whole(scope)) else {
            return request;
        };
        let number = match &scope {
            Scope::Element(key) => doc.element_numbers.get(key).map(|own| own.to_string()),
            Scope::Assembly(id) => doc.assemblies.get(*id).and_then(|own| own.label()),
            Scope::Group(_) => None,
            scope => Some(self.numbers_on(scope, letter, at)),
        };
        let name = Some(name.trim().to_owned()).filter(|name| !name.is_empty() && !is_named);
        Request {
            name: name.unwrap_or_else(|| request.name.clone()),
            number: number.unwrap_or_default(),
            scope,
            ..request
        }
    }

    /// The kept plans whose last print does not show the drawing as it is now, each by the name of its
    /// set and its own, and how many still do.
    pub(crate) fn drawings_out_of_date(
        &self,
        shared: &Shared,
        unknown: &mut usize,
    ) -> (Vec<(Option<String>, String)>, usize) {
        let mut stale = Vec::new();
        let mut right = 0;
        let drawings = &self.history.state().drawings;
        for drawing in drawings.iter().filter(|own| own.printed.is_some()) {
            if self.is_asleep(drawing.id) {
                continue;
            }
            match self.drawing_print_state(drawing, shared) {
                State::Current => right += 1,
                State::Unknown => *unknown += 1,
                _ => {
                    let set = drawings.set_of(drawing.id).map(|set| set.name.clone());
                    stale.push((set, drawing.name.clone()));
                }
            }
        }
        (stale, right)
    }

    /// The numbers of the elements on a plan, or a number of its own if there are none.
    pub(super) fn numbers_on(&self, scope: &Scope, letter: &str, number: u64) -> String {
        let own = self.elements_on(&self.plan_scope(scope));
        let own: BTreeSet<u32> = own.into_iter().map(|(number, ..)| number).collect();
        if own.is_empty() {
            self.no_element(letter, number)
        } else {
            in_short(&own)
        }
    }

    /// The number that a plan has today. Sheets that are out show another one when elements were numbered anew.
    pub(crate) fn number_now(&self, request: &Request) -> String {
        let doc = self.history.state();
        let printed = &request.number;
        let (own, letter) = match &request.scope {
            Scope::Element(key) => {
                let own = doc.element_numbers.get(key);
                (own.map(|own| own.to_string()), "")
            }
            Scope::Assembly(id) => {
                let element = doc.elements_by_assembly().remove(id);
                let element = element.and_then(|key| doc.element_numbers.get(&key));
                let own = doc.assemblies.get(*id).and_then(|own| own.label());
                let letter = if request.german { "B" } else { "A" };
                (element.map(|own| own.to_string()).or(own), letter)
            }
            Scope::Part(id) => {
                let own = doc.number(PRODUCTION, ElementId(*id));
                return own.map(|own| own.to_string()).unwrap_or_default();
            }
            // A plan that somebody put together himself has none.
            Scope::All | Scope::Ids(_) => (None, ""),
            _ if request.number.is_empty() => (None, ""),
            scope => {
                let own = self.elements_on(&self.plan_scope(scope));
                let own: BTreeSet<u32> = own.into_iter().map(|(number, ..)| number).collect();
                if !own.is_empty() {
                    return in_short(&own);
                }
                let letter = match (scope, request.german) {
                    (Scope::Group(_), _) => "G",
                    (Scope::Construction(_), true) => "K",
                    (Scope::Construction(_), false) => "C",
                    _ => "S",
                };
                (None, letter)
            }
        };
        if let Some(own) = own {
            return own;
        }
        // Older versions counted the plans. Such a number may be that of an element, which this plan does not show.
        let is_of_another = printed
            .parse::<u32>()
            .is_ok_and(|number| doc.element_numbers.all().any(|own| own == number));
        if is_of_another && !letter.is_empty() {
            format!("{letter}{printed}")
        } else {
            printed.clone()
        }
    }

    /// Roofs that are not divided and dormers, which are no elements and so have no sheet of one.
    pub(crate) fn roofs_without_elements(&self) -> Option<Message> {
        self.roofs_without_plans(None)
    }

    pub(super) fn roofs_without_plans(
        &self,
        scope: Option<&BTreeSet<ElementId>>,
    ) -> Option<Message> {
        let (mut en, mut de) = (Vec::new(), Vec::new());
        for own in self.history.state().constructions.iter() {
            let Recipe::Roof(plan) = &own.recipe else {
                continue;
            };
            if scope.is_some_and(|ids| !own.parts().any(|(_, id)| ids.contains(&id))) {
                continue;
            }
            if own.elements.is_empty() {
                en.push(format!("{} (not divided)", own.name));
                de.push(format!("{} (nicht geteilt)", own.name));
            }
            let count = scope.map_or(plan.dormers.len(), |ids| {
                plan.dormers
                    .iter()
                    .filter(|d| {
                        let key = plan.dormer_key(d);
                        own.part_keys()
                            .any(|(part, id)| part.starts_with(&key) && ids.contains(&id))
                    })
                    .count()
            });
            if count > 0 {
                let words = plural(count, "dormer", "dormers");
                en.push(format!("{count} {words} in {}", own.name));
                let words = plural(count, "Gaube", "Gauben");
                de.push(format!("{count} {words} in {}", own.name));
            }
        }
        let shown = |mut all: Vec<String>| {
            if all.len() > MOST_ROOFS {
                all.truncate(MOST_ROOFS);
                all.push("…".into());
            }
            all.join(", ")
        };
        (!en.is_empty()).then(|| {
            Message::new(
                format!(
                    "Without an element sheet, because they are no elements: {}.",
                    shown(en)
                ),
                format!(
                    "Ohne Elementblatt, weil sie keine Elemente sind: {}.",
                    shown(de)
                ),
            )
        })
    }

    /// The names of the elements in the element list that no printed plan shows by themselves, with their numbers.
    pub(crate) fn elements_without_sheet(&self) -> Vec<(u32, String)> {
        let missing = self.unprinted_elements(false).into_iter();
        missing.map(|(number, name, _)| (number, name)).collect()
    }

    /// The drawing list includes undivided elements even before the first print.
    pub(super) fn unprinted_elements(
        &self,
        drawing_list: bool,
    ) -> Vec<(u32, String, BTreeSet<ElementId>)> {
        let doc = self.history.state();
        let mut printed: BTreeSet<&str> = BTreeSet::new();
        let printed_plans = doc.printed_plans.values();
        let of_print = |plan: &PrintedPlan| serde_json::from_value(plan.request.clone()).ok();
        let kept = doc.drawings.iter().filter(|own| own.printed.is_some());
        let requests: Vec<Request> = printed_plans
            .filter_map(of_print)
            .chain(kept.filter_map(|own| own.request()))
            .collect();
        for request in &requests {
            // The layers alone are no sheet to build it by.
            let is_overview = [
                request.ground.is_some(),
                request.permit.is_some(),
                request.load.is_some(),
            ]
            .contains(&true);
            if is_overview || !matches!(request.layers, Layers::Framing | Layers::All) {
                continue;
            }
            let own = match &request.scope {
                Scope::Element(key) => self.pieces().find(|(_, own)| own.key == *key),
                Scope::All
                | Scope::Storey(_)
                | Scope::Level(_)
                | Scope::NoStorey
                | Scope::Part(_) => None,
                scope => self.element_of(&self.plan_scope(scope)),
            };
            printed.extend(own.map(|(_, element)| element.key.as_str()));
        }
        let names = self.element_names();
        let mut missing: Vec<_> = self
            .pieces()
            .filter(|(_, own)| !printed.contains(own.key.as_str()))
            .filter(|(_, own)| drawing_list || own.is_carried || !printed.is_empty())
            .collect();
        missing.sort_by(|(_, a), (_, b)| in_order(a, b));
        let carriers = doc.carriers();
        let missing = missing.into_iter().map(|piece| {
            let own = piece.1;
            let number = doc.element_numbers.get(&own.key).unwrap_or_default();
            let name = names.get(&own.key).unwrap_or(&own.name).clone();
            (number, name, carriers.parts(piece))
        });
        missing.collect()
    }

    /// Compares the content, not the identity of a load at a given number.
    pub(crate) fn print_matches(
        &self,
        key: &str,
        printed: &PrintedPlan,
        request: &mut Request,
        shared: &Shared,
    ) -> Result<State, CommandError> {
        if printed.fingerprint.contains(":visible:") {
            request.live = true;
            request.scope = self.visible_scope()?;
        }
        // Batch titles follow the object, unlike the title of a single plan. The key of a batch plan names the object,
        // and behind it the side if the title has one too.
        let doc = self.history.state();
        let (own, name) = match &request.scope {
            Scope::Assembly(id) => (
                format!("assembly {id}"),
                doc.assemblies
                    .get(*id)
                    .map(|a| plan_name(&a.name, request.german, true)),
            ),
            Scope::Construction(id) => (
                format!("construction {id}"),
                doc.constructions
                    .iter()
                    .find(|c| c.id == *id)
                    .map(|c| plan_name(&c.name, request.german, false)),
            ),
            Scope::Element(own) => (
                element_plan(own),
                self.element_names().remove(own).or_else(|| {
                    self.pieces()
                        .find(|(_, e)| &e.key == own)
                        .map(|(_, e)| e.name.clone())
                }),
            ),
            _ => (String::new(), None),
        };
        if let (Some(name), Some(side)) = (name, key.strip_prefix(&own)) {
            request.name = name + side;
        }
        let (input, ..) = self.plan_input(request, shared)?;
        Ok(doc.print_state(&printed.fingerprint, &input.fingerprint()))
    }

    /// The printed plans that no longer match their parts, by name, and how many are right.
    pub(crate) fn plans_out_of_date(
        &self,
        shared: &Shared,
        unknown: &mut usize,
    ) -> (Vec<String>, usize) {
        let mut stale = Vec::new();
        let mut right = 0usize;
        for (key, printed) in &self.history.state().printed_plans {
            let request: Option<Request> = serde_json::from_value(printed.request.clone()).ok();
            let name = request
                .as_ref()
                .map_or_else(|| key.clone(), |r| r.name.clone());
            if printed.needs_storey() {
                *unknown += 1;
                continue;
            }
            let current =
                request.and_then(|mut r| self.print_matches(key, printed, &mut r, shared).ok());
            match current {
                Some(State::Current) => right += 1,
                Some(State::Unknown) => *unknown += 1,
                _ => stale.push(name),
            }
        }
        (stale, right)
    }
}

/// Most roofs that the check of the sheets names.
const MOST_ROOFS: usize = 10;

/// By this name the document keeps the plan of an element.
pub(super) fn element_plan(key: &str) -> String {
    format!("element {key}")
}

/// The constructions of which no part is in a storey.
pub(super) fn without_storey(doc: &Doc) -> BTreeSet<u64> {
    let own = doc.constructions.iter();
    let own = own.filter(|c| c.recipe.storeys().is_empty());
    own.map(|c| c.id).collect()
}

/// Says that single timbers stand askew to the views of a house.
pub(super) fn said_askew() -> Message {
    Message::new(
        "Single timbers stand askew to the views, which show the distances along them shortened. A plan of these timbers alone is square to them: select them, then type `plansheet`.",
        "Einzelne Hölzer stehen schräg zu den Ansichten; Abstände längs von ihnen sind dort verkürzt. Ein Plan nur von diesen Hölzern steht gerade zu ihnen: Hölzer wählen, dann „übersicht“.",
    )
}
