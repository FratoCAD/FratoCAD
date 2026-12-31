//! Alterations. The address of a mark is the drawing-wide number, not a construction
//! (several walls share one), nor the current collection of studs.
mod file;
pub(crate) mod ink;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, ParamSpec, Text,
};
use frato_drawing::{OldParts, PartState, count_states, joined_state};
use frato_timber::ElementId;
use serde_json::json;

use crate::commands::{nothing_selected, refused};
use crate::doc::Doc;
use crate::element_numbers::in_order;
use crate::modules::Module;
use crate::params::Args;
use crate::recipe::{Numbers, Recipe};
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};
use crate::walls::{flag, numbers};

pub(crate) static MODULE: Module = Module {
    specs: &[MARK],
    run: |session, _, args| session.mark_building(args),
    available: |_, _, _| Ok(()),
};

const MARK: CommandSpec = spec(
    "building.mark",
    t("buildingstate", "bauzustand"),
    t(
        "Mark existing, demolished or new work",
        "Bestand, Abbruch oder Neubau kennzeichnen",
    ),
    t(
        "Pick a part to mark its whole wall, floor, roof or stair. A wall includes its present openings. New clears the mark.",
        "Ein Holz wählen, um die ganze Wand, Decke, das Dach oder die Treppe zu kennzeichnen. Zur Wand gehören die jetzigen Öffnungen. Neubau löscht die Kennzeichnung.",
    ),
    CommandGroup::Edit,
    None,
    &[
        p(
            "mark",
            "State",
            "Bauzustand",
            ParamKind::Choice(&[
                choice("existing", "Existing", "Bestand"),
                choice("demolished", "Demolished", "Abbruch"),
                choice("new", "New", "Neubau"),
            ]),
            Fallback::Required,
        ),
        ELEMENTS,
        flag("all", "Whole drawing", "Ganze Zeichnung"),
        numbers("wall", "Wall", "Wand"),
        numbers("opening", "Wall opening", "Wandöffnung"),
        numbers("floor", "Floor", "Decke"),
        numbers("roof", "Roof", "Dach"),
        numbers("stair", "Stair", "Treppe"),
        numbers("canopy", "Canopy or carport", "Vordach oder Carport"),
        numbers("railing", "Railing", "Geländer"),
        numbers("timberwall", "Half-timber wall", "Fachwerkwand"),
    ],
);

fn kinds() -> impl Iterator<Item = &'static ParamSpec> {
    MARK.params
        .iter()
        .filter(|p| matches!(p.kind, ParamKind::Counts))
}

pub(crate) const STAGE: ParamSpec = p(
    "stage",
    "Stage",
    "Stand",
    ParamKind::Choice(&[
        choice("change", "Change", "Umbau"),
        choice("before", "Before", "Vorher"),
        choice("after", "After", "Nachher"),
    ]),
    Fallback::Optional,
);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Stage {
    #[default]
    Change,
    Before,
    After,
}

impl Stage {
    pub fn is_change(&self) -> bool {
        *self == Self::Change
    }

    pub fn saved_in(recipe: &serde_json::Value) -> bool {
        ["ground", "permit"]
            .iter()
            .any(|&key| recipe.get(key).and_then(|own| own.get("stage")).is_some())
    }

    pub fn of(args: &Args) -> Self {
        match args.choice("stage") {
            Some("before") => Self::Before,
            Some("after") => Self::After,
            _ => Self::Change,
        }
    }
}
type Target = (&'static str, u64);

fn part(id: ElementId) -> Target {
    ("part", id.0)
}

fn unit(kind: &'static str, number: u32) -> Target {
    (kind, u64::from(number))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Existing,
    Demolished,
}

/// The state of a part by its mark: what has none is to be made.
pub(crate) fn state_of(mark: Option<Mark>) -> PartState {
    match mark {
        None => PartState::New,
        Some(Mark::Existing) => PartState::Existing,
        Some(Mark::Demolished) => PartState::Demolished,
    }
}

/// The state of a bolt or plate. As in the list of hardware it is to be made as long as one of its parts is new.
pub(crate) fn fastener_state(marks: &HashMap<ElementId, Mark>, parts: &[u64]) -> PartState {
    let mark = |id: &u64| marks.get(&ElementId(*id)).copied();
    joined_state(parts.iter().map(|id| state_of(mark(id))))
}

/// The first of these names, and how many more there are.
fn few(names: impl ExactSizeIterator<Item = String>) -> String {
    const MOST: usize = 3;
    let count = names.len();
    let mut few: Vec<_> = names.take(MOST).collect();
    if count > MOST {
        few.push(format!("+{}", count - MOST));
    }
    few.join(", ")
}

/// Says that these elements get no plan, because they go.
pub(crate) fn without_plan(names: Vec<String>) -> Option<Message> {
    let count = names.len();
    let names = few(names.into_iter());
    (count > 0).then(|| {
        Message::new(
            format!("Without a plan: {count} demolished ({names})."),
            format!("Ohne Plan: {count} Abbruch ({names})."),
        )
    })
}

/// The word for a mark in the column of a list.
pub(crate) fn state_label(mark: Option<Mark>) -> Text {
    match mark {
        None => t("New", "Neubau"),
        Some(Mark::Existing) => t("Existing", "Bestand"),
        Some(Mark::Demolished) => t("Demolished", "Abbruch"),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Building(BTreeMap<Target, Mark>);

/// Only the address book of the current revision. Never save a reverse index.
#[derive(Default)]
struct Targets {
    all: BTreeSet<Target>,
    host: BTreeMap<Target, Target>,
    owners: HashMap<ElementId, Target>,
}

impl Targets {
    fn of(doc: &Doc) -> Self {
        let mut targets = Self::default();
        for own in doc.constructions.iter() {
            if let Recipe::Walls(plan) = &own.recipe {
                for opening in &plan.set.openings {
                    targets
                        .host
                        .insert(unit("opening", opening.id.0), unit("wall", opening.wall.0));
                }
            }
            for (kind, number) in own.recipe.numbers() {
                if kinds().any(|p| p.name == kind) {
                    targets.all.insert(unit(kind, number));
                }
            }
            for (number, id) in own.parts() {
                targets.owners.insert(id, owner(&own.recipe, number));
            }
        }
        for (id, _) in doc.model.elements() {
            if !targets.owners.contains_key(&id) {
                targets.all.insert(part(id));
            }
        }
        targets
    }

    fn of_part(&self, id: ElementId) -> Target {
        self.owners.get(&id).copied().unwrap_or_else(|| part(id))
    }

    fn chosen(&self, args: &Args) -> Result<BTreeSet<Target>, CommandError> {
        let mut chosen = BTreeSet::new();
        for p in kinds() {
            let kind = p.name;
            for number in args.numbers_of(kind).unwrap_or_default() {
                let key = unit(kind, number);
                if !self.all.contains(&key) {
                    let label = p.label;
                    return Err(refused(
                        format!("{} {number} is not in this drawing.", label.en),
                        format!("{} {number} gibt es in dieser Zeichnung nicht.", label.de),
                    ));
                }
                chosen.insert(key);
            }
        }
        if args.flag("all") == Some(true) {
            chosen.clone_from(&self.all);
        }
        if chosen.is_empty() || args.given("elements") {
            for &id in args.elements("elements").unwrap_or_default() {
                let key = self.of_part(id);
                if !self.all.contains(&key) {
                    let n = id.0;
                    return Err(refused(
                        format!("Cannot mark part #{n}."),
                        format!("Teil #{n} lässt sich nicht kennzeichnen."),
                    ));
                }
                chosen.insert(key);
            }
        }
        if chosen.is_empty() {
            return Err(nothing_selected());
        }
        for (&opening, wall) in &self.host {
            if chosen.contains(wall) {
                chosen.insert(opening);
            }
        }
        Ok(chosen)
    }
}

fn owner(recipe: &Recipe, number: u32) -> Target {
    if let Recipe::Window(window) = recipe
        && let Some(opening) = window.opening
    {
        return unit("opening", opening);
    }
    unit(recipe.unit_kind(), number)
}

impl Session {
    fn mark_building(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let doc = self.history.state();
        let targets = Targets::of(doc);
        let chosen = targets.chosen(args)?;
        let mark = match args.choice("mark") {
            Some("existing") => Some(Mark::Existing),
            Some("demolished") => Some(Mark::Demolished),
            _ => None,
        };
        let mut next = doc.building.clone();
        for target in chosen {
            if let Some(mark) = mark {
                next.0.insert(target, mark);
            } else {
                next.0.remove(&target);
            }
        }
        let ends = if mark == Some(Mark::Demolished) {
            doc.joists_over_demolition(&next)?
        } else {
            0
        };
        let existing = next.0.values().filter(|&&m| m == Mark::Existing).count();
        let demolished = next.0.len() - existing;
        let unmarked: BTreeSet<_> = targets
            .owners
            .values()
            .filter(|k| !targets.all.contains(k))
            .collect();
        let new = targets.all.len().saturating_sub(next.0.len()) + unmarked.len();
        let mut out = if doc.building == next {
            Outcome::default()
        } else {
            self.edit(Message::from(MARK.label), None, move |doc, _| {
                doc.building = next;
                Ok(())
            })?
        };
        out.value = json!({"existing":existing,"demolished":demolished,"new":new});
        out.notes.push(Message::new(
            format!("Existing: {existing}, demolished: {demolished}, new: {new}."),
            format!("Bestand: {existing}, Abbruch: {demolished}, Neubau: {new}."),
        ));
        if ends > 0 {
            out.notes.push(Message::new(
                format!("Joists ending on walls now marked for demolition: {ends}. Check the bearings before removing the walls."),
                format!("Deckenbalken mit Ende auf den gewählten Abbruchwänden: {ends}. Vor dem Abbruch die Auflager prüfen."),
            ));
        }
        for (_, number) in unmarked {
            out.notes.push(Message::new(format!("Window {number} has no host opening: cannot mark it, counted as new."),format!("Fenster {number} hat keine Wandöffnung: nicht kennzeichenbar, als Neubau gezählt.")));
        }
        if demolished > 0 {
            out.notes.push(Message::new(
                "Demolished work is left out of orders, BTLx and crane loads.",
                "Abbruch zählt nicht in Bestellung, BTLx und Kranlasten.",
            ));
        }
        Ok(out)
    }
}

impl Building {
    pub fn present(&self, kind: &'static str, number: u32) -> bool {
        self.mark(kind, number) != Some(Mark::Demolished)
    }

    pub fn structure(&self) -> Self {
        Self(
            self.0
                .iter()
                .filter(|((kind, _), _)| *kind != "part")
                .map(|(&key, &mark)| (key, mark))
                .collect(),
        )
    }

    pub fn mark(&self, kind: &'static str, number: u32) -> Option<Mark> {
        self.0.get(&unit(kind, number)).copied()
    }

    /// The mark of a wall, a floor or a roof.
    pub fn of(&self, recipe: &Recipe, number: u32) -> Option<Mark> {
        self.0.get(&owner(recipe, number)).copied()
    }

    pub fn demolished(&self, recipe: &Recipe, number: u32) -> bool {
        self.of(recipe, number) == Some(Mark::Demolished)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The same renumbering that changes the recipe, including openings without windows.
    pub fn copied(&self, numbers: &Numbers) -> Self {
        let mut copies = Self::default();
        for (&(kind, old), &new) in numbers {
            if let Some(&mark) = self.0.get(&unit(kind, old)) {
                copies.0.insert(unit(kind, new), mark);
            }
        }
        copies
    }

    pub fn extend(&mut self, other: Self) {
        self.0.extend(other.0);
    }
}

fn demolition(n: u64) -> CommandError {
    refused(
        format!("No new opening or window: wall {n} is marked for demolition."),
        format!("Keine neue Öffnung und kein Fenster: Wand {n} ist zum Abbruch gekennzeichnet."),
    )
}

impl Doc {
    fn joists_over_demolition(&self, next: &Building) -> Result<usize, CommandError> {
        let plans = self.constructions.plans();
        let walls: BTreeMap<_, _> = crate::walls::walls_of(&plans)
            .filter(|w| self.building.present("wall", w.id.0) && !next.present("wall", w.id.0))
            .map(|w| (w.id.0, w))
            .collect();
        let mut ends = BTreeSet::new();
        for own in self.constructions.iter() {
            let Recipe::Floor(floor) = &own.recipe else {
                continue;
            };
            let mut lost = floor
                .walls
                .iter()
                .filter(|w| !w.on_top)
                .filter_map(|w| walls.get(&w.id))
                .peekable();
            if lost.peek().is_none() || !next.present("floor", floor.number) {
                continue;
            }
            let mut built = floor.worked_out().map_err(CommandError::Refused)?;
            let id = |m: &frato_floor::Member| own.part(&format!("f{}/{}", floor.number, m.key));
            // Count the pieces still there, where the carpenter put them.
            for member in &mut built.members {
                if let Some(part) = id(member).and_then(|id| self.model.element(id)) {
                    member.frame = part.frame;
                    member.length = part.length();
                }
            }
            for wall in lost {
                ends.extend(crate::resting::ending_at(wall, floor, &built).filter_map(id));
            }
        }
        Ok(ends.len())
    }

    pub fn plans_for_edit(&self) -> crate::recipe::Plans {
        let mut plans = self.constructions.plans();
        plans.building = self.building.structure();
        plans
    }

    /// One policy for lists and files. Only count parts in the output's own scope.
    pub fn output(
        &self,
        what: &str,
        scope: impl IntoIterator<Item = ElementId>,
    ) -> (BTreeSet<ElementId>, Option<Message>) {
        use Mark::{Demolished, Existing};
        let opening = matches!(what, "order" | "material" | "cutting" | "btlx");
        let buy = opening || matches!(what, "purchase" | "sheets");
        let all = what == "all";
        let mut left = BTreeSet::new();
        if self.building.is_empty()
            && (buy || all || matches!(what, "new" | "after" | "btlx_chosen"))
        {
            return (left, None);
        }
        let marks = self.part_marks();
        let mut states = Vec::new();
        for id in scope {
            let mark = marks.get(&id).copied();
            let keep = match what {
                "all" => true,
                "plan_before" => mark.is_some(),
                "after" | "plan_after" | "btlx_chosen" => mark != Some(Demolished),
                "existing" => mark == Some(Existing),
                "demolished" => mark == Some(Demolished),
                _ => mark.is_none(),
            };
            if !keep {
                left.insert(id);
            }
            states.push(state_of(mark));
        }
        // The same count as on part sheets and plans.
        let (
            _,
            OldParts {
                existing,
                demolished,
                ..
            },
        ) = count_states(states);
        let count = left.len();
        let names = few(left.iter().map(|id| self.model.called(*id)));
        let mut note = if all && existing + demolished > 0 {
            Some(Message::new(
                format!("Included: {existing} existing, {demolished} demolished."),
                format!("Enthalten: {existing} Bestand, {demolished} Abbruch."),
            ))
        } else if what == "btlx_chosen" && existing + demolished > 0 {
            Some(Message::new(
                format!(
                    "Demolished parts omitted: {demolished}. Existing parts included: {existing}."
                ),
                format!("Abbruch ausgelassen: {demolished}. Bestand enthalten: {existing}."),
            ))
        } else if count == 0 {
            None
        } else if buy {
            Some(Message::new(
                format!("Parts omitted: {existing} existing, {demolished} demolished ({names})."),
                format!("Teile weggelassen: {existing} Bestand, {demolished} Abbruch ({names})."),
            ))
        } else {
            let (en, de) = match what {
                "plan_before" => (" new", " Neubau"),
                "plan_after" => (" demolished", " Abbruch"),
                _ => ("", ""),
            };
            Some(Message::new(
                format!("Parts omitted by building state: {count}{en} ({names})."),
                format!("Wegen Bauzustand weggelassene Teile: {count}{de} ({names})."),
            ))
        };
        if opening {
            for (w, o) in self.new_openings() {
                let text = note.get_or_insert_with(|| Message::new("", ""));
                text.en += &format!(
                    " Timber for new openings in existing walls is not included: wall {w} (opening {o})."
                );
                text.de += &format!(
                    " Hölzer für neue Öffnungen in bestehenden Wänden sind nicht enthalten: Wand {w} (Öffnung {o})."
                );
            }
        }
        (left, note)
    }

    /// The elements that go, which are no [`Doc::pieces`], by their names and with their parts.
    pub fn elements_to_go(&self) -> Vec<(String, BTreeSet<ElementId>)> {
        if self.building.is_empty() {
            return Vec::new();
        }
        let homes = self.constructions.iter();
        let mut going: Vec<_> = homes
            .flat_map(|home| home.elements.iter().map(move |own| (home, own)))
            .filter(|(home, own)| self.building.demolished(&home.recipe, own.of.number()))
            .collect();
        going.sort_by(|(_, a), (_, b)| in_order(a, b));
        let names = self.element_names();
        let going = going.into_iter().map(|(home, own)| {
            let name = names.get(&own.key).unwrap_or(&own.name).clone();
            let parts = own.parts.iter().filter_map(|key| home.part(key));
            (name, parts.collect())
        });
        going.collect()
    }

    pub fn purchases(&self) -> (BTreeSet<ElementId>, Option<Message>) {
        self.output("purchase", self.model.elements().map(|(id, _)| id))
    }

    pub fn new_openings(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let plans = self.constructions.iter().filter_map(|c| match &c.recipe {
            Recipe::Walls(plan) => Some(&plan.set.openings),
            _ => None,
        });
        plans.flatten().filter_map(|o| {
            let (w, id) = (o.wall.0, o.id.0);
            (self.building.mark("wall", w) == Some(Mark::Existing)
                && self.building.mark("opening", id).is_none())
            .then_some((w, id))
        })
    }

    /// Resolve once per list, not once for every timber in it.
    pub fn part_marks(&self) -> HashMap<ElementId, Mark> {
        if self.building.is_empty() {
            return HashMap::new();
        }
        let targets = Targets::of(self);
        self.model
            .elements()
            .filter_map(|(id, _)| Some((id, *self.building.0.get(&targets.of_part(id))?)))
            .collect()
    }

    /// Copies of single parts, including copies that did not keep their construction.
    /// The final reconciliation discards these provisional rows for regenerated units.
    pub fn copy_marks(
        &mut self,
        source: Option<&Self>,
        pairs: impl IntoIterator<Item = (ElementId, ElementId)>,
    ) {
        let from = source.unwrap_or(self);
        if from.building.is_empty() {
            return;
        }
        let targets = Targets::of(from);
        let marks: Vec<_> = pairs
            .into_iter()
            .filter_map(|(old, new)| {
                Some((part(new), *from.building.0.get(&targets.of_part(old))?))
            })
            .collect();
        self.building.0.extend(marks);
    }

    /// One settlement at the end of the edit, before following rooms. A part can
    /// lose its owner without changing its number (dissolve, mirror, take out).
    pub fn settle_marks(&mut self, before: &Self) -> Result<(), CommandError> {
        if self.building.is_empty() {
            return Ok(());
        }
        let now = Targets::of(self);
        if before.constructions != self.constructions && !before.building.is_empty() {
            for own in before.constructions.iter() {
                for (number, id) in own.parts() {
                    if now.all.contains(&part(id))
                        && let Some(&mark) = before.building.0.get(&owner(&own.recipe, number))
                    {
                        self.building.0.insert(part(id), mark);
                    }
                }
            }
        }
        self.building.0.retain(|key, _| now.all.contains(key));
        // A window can be fitted to an opening that was already there when the wall was marked.
        if self.constructions != before.constructions {
            let fitted = |own: &crate::constructions::Construction| match &own.recipe {
                Recipe::Window(window) => Some((window.number, window.opening?)),
                _ => None,
            };
            let old: BTreeSet<_> = before.constructions.iter().filter_map(fitted).collect();
            for pair @ (_, id) in self.constructions.iter().filter_map(fitted) {
                if !old.contains(&pair)
                    && let Some(wall) = now.host.get(&unit("opening", id))
                    && before.building.0.get(wall) == Some(&Mark::Demolished)
                {
                    return Err(demolition(wall.1));
                }
            }
        }
        // Moving an opening to another wall has to obey the same rule as marking it.
        for (opening, wall) in now.host {
            let host = self.building.0.get(&wall);
            let here = self.building.0.get(&opening);
            if here.is_some() && host.is_none() {
                return Err(refused(
                    "A new wall cannot have an old opening.",
                    "Eine neue Wand kann keine alte Öffnung haben.",
                ));
            }
            if host == Some(&Mark::Demolished) && here != host {
                return Err(demolition(wall.1));
            }
            if here != host && here == Some(&Mark::Demolished) {
                return Err(refused(
                    "Mark the whole wall for demolition. Bricking up just an opening is not supported.",
                    "Die ganze Wand zum Abbruch kennzeichnen. Eine einzelne Öffnung zuzumauern ist noch nicht möglich.",
                ));
            }
        }
        Ok(())
    }

    /// The after state, for calculations only. No rebuilding and no hidden/selection changes.
    pub fn after_change(&self) -> Cow<'_, Self> {
        self.at_stage(Stage::After)
    }

    /// What can still be seen, as opposed to what the dimensions measure.
    pub fn shown_at(&self, stage: Stage) -> Cow<'_, Self> {
        if stage.is_change() {
            Cow::Borrowed(self)
        } else {
            self.at_stage(stage)
        }
    }

    pub fn at_stage(&self, stage: Stage) -> Cow<'_, Self> {
        let before = stage == Stage::Before;
        if self.building.is_empty()
            || (!before && !self.building.0.values().any(|m| *m == Mark::Demolished))
        {
            return Cow::Borrowed(self);
        }
        let targets = Targets::of(self);
        let present = |key| {
            if before {
                self.building.0.contains_key(&key)
            } else {
                self.building.0.get(&key) != Some(&Mark::Demolished)
            }
        };
        let ids = self
            .model
            .elements()
            .map(|(id, _)| id)
            .filter(|&id| present(targets.of_part(id)))
            .collect();
        let mut out = self.clone();
        out.model = self.model.only(&ids);
        out.constructions.retain_units(
            |recipe, number| present(owner(recipe, number)),
            |id| present(unit("opening", id)),
        );
        out.constructions.prune(&mut out.model);
        out.assemblies.prune(|id| out.model.element(id).is_some());
        out.building = Building::default();
        Cow::Owned(out)
    }

    pub fn after_snapshot(self: &Arc<Self>) -> Arc<Self> {
        match self.after_change() {
            Cow::Borrowed(_) => Arc::clone(self),
            Cow::Owned(doc) => Arc::new(doc),
        }
    }
}
