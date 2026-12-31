//! The name of a storey, such as `EG`, on walls, floors, roofs, stairs and loose timbers. It says how things
//! belong together for lists, plans, views and exchange files, and carries no height. The parts have it
//! as an attribute; of a wall or floor it stands in the recipe, which gives it to all parts.
//! Specification: `docs/specs/floor.md`, section 7.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
};
use frato_command::{ParamKind, ParamSpec, plural};
use frato_timber::{Element, ElementId, Model};
use frato_wall::Wall;
use serde_json::json;

use crate::commands::{model_error, nothing_selected};
use crate::constructions::{Change, named, rework};
use crate::doc::Doc;
use crate::floor_plan::Surface;
use crate::floor_walls::supports;
use crate::modules::Module;
use crate::one_level::{ONE_STOREY, is_in_storey, storey_height};
use crate::params::{Args, bad, need, shorten};
use crate::recipe::{Plans, Recipe};
use crate::session::Session;
use crate::specs::{ELEMENTS, p, spec, t};
use crate::walls::plans_of;

/// A copy that stands higher or lower by this much is in another storey, in mm.
const APART: f64 = 1000.0;
/// A wall within this distance of the top of a floor stands on it, in mm.
const NEAR: f64 = 50.0;
/// Longest name of a storey, in characters.
const MOST: usize = 80;

/// For the commands that make something.
pub(crate) const STOREY: ParamSpec = p(
    "storey",
    "Name of the storey",
    "Name des Geschosses",
    ParamKind::Text,
    Fallback::Optional,
);

/// For the commands that look at what is there.
pub(crate) const IN_STOREY: ParamSpec = p(
    "storey",
    "Only this storey, by its name",
    "Nur dieses Geschoss, mit seinem Namen",
    ParamKind::Text,
    Fallback::Optional,
);

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "storey.name" => session.storey_name(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, selection| {
        if selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        Ok(())
    },
};

static SPECS: &[CommandSpec] = &[spec(
    "storey.name",
    t("storey", "geschoss"),
    t("Name the storey", "Geschoss benennen"),
    t(
        "Says in which storey the chosen timbers are; of walls, floors, roofs and stairs one timber stands for all. Lists, plans, views and IFC files go by that name. An empty name takes it away. New walls, floors and stairs take the name from the walls at their level.",
        "Sagt, in welchem Geschoss die gewählten Hölzer sind; bei Wänden, Decken, Dächern und Treppen steht ein Holz für alle. Listen, Pläne, Ansichten und IFC-Dateien richten sich nach diesem Namen. Ein leerer Name nimmt ihn weg. Neue Wände, Decken und Treppen übernehmen ihn von den Wänden auf ihrer Höhe.",
    ),
    CommandGroup::Edit,
    None,
    &[
        ELEMENTS,
        p(
            "name",
            "Name of the storey (EG, first floor …)",
            "Name des Geschosses (EG, OG, Dachgeschoss …)",
            ParamKind::Text,
            Fallback::Required,
        ),
    ],
)];

/// Two names that mean the same storey.
pub(crate) fn is_same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The name that a parameter gives.
pub(crate) fn given(args: &Args, param: &str) -> Result<Option<String>, CommandError> {
    let Some(name) = args.text(param).map(str::trim) else {
        return Ok(None);
    };
    if name.chars().count() > MOST || name.contains(char::is_control) {
        return Err(bad(
            param,
            format!("may have up to {MOST} characters in one line"),
            format!("Der Name darf bis zu {MOST} Zeichen in einer Zeile haben"),
        ));
    }
    Ok(Some(name.to_owned()))
}

/// A storey has one datum even if each wall starts at a different height.
pub(crate) fn datum(doc: &Doc, wall: &Wall) -> f64 {
    if wall.cross.foot.is_some() {
        for own in doc.constructions.iter() {
            if let Recipe::Floor(f) = &own.recipe
                && f.slope.is_some()
                && (f.height_at(crate::floor_plan::Surface::Top, wall.start) - wall.base).abs()
                    < 0.5
                && crate::stacking::meets(f, wall)
            {
                return f.lowest(Surface::Top);
            }
        }
    }
    storey_height(wall)
}

/// The names in a drawing with the height at which each storey begins, from the lowest one up: that is the
/// lowest foot of its walls or, without walls, its lowest timber.
pub(crate) fn storeys(doc: &Doc) -> Vec<(String, f64)> {
    let mut feet: BTreeMap<&str, f64> = BTreeMap::new();
    let walls = doc.constructions.iter().flat_map(|construction| {
        let (walls, timber) = match &construction.recipe {
            Recipe::Walls(plan) => (plan.set.walls.as_slice(), None),
            Recipe::Timberwall(wall) => (&[][..], Some((&wall.storey, wall.base))),
            _ => (&[][..], None),
        };
        walls
            .iter()
            .map(|wall| (&wall.storey, datum(doc, wall)))
            .chain(timber)
    });
    for (name, base) in walls.filter(|(name, _)| !name.is_empty()) {
        let foot = feet.entry(name).or_insert(f64::MAX);
        *foot = foot.min(base);
    }
    let mut lowest: BTreeMap<&str, f64> = BTreeMap::new();
    for (_, element) in doc.model.elements() {
        let name = element.attributes.storey.as_str();
        if name.is_empty() || feet.contains_key(name) {
            continue;
        }
        let low = element.bounds().map_or(f64::MAX, |bounds| bounds.min.z);
        let lowest = lowest.entry(name).or_insert(low);
        *lowest = lowest.min(low);
    }
    feet.append(&mut lowest);
    let mut storeys: Vec<(String, f64)> = feet
        .into_iter()
        .map(|(name, z)| (name.to_owned(), if z < f64::MAX { z } else { 0.0 }))
        .collect();
    storeys.sort_by(|a, b| a.1.total_cmp(&b.1));
    storeys
}

/// The storeys of a drawing in which nobody named one, for files that need them: one for each level on which walls stand,
/// from the lowest one up, and what stands where.
pub(crate) struct Levels {
    measured: BTreeMap<u32, f64>,
    /// The heights at which they begin; never empty.
    pub feet: Vec<f64>,
    /// Where the walls and stairs stand, by construction and unit.
    units: BTreeMap<(u64, u32), f64>,
    owners: HashMap<ElementId, (u64, u32)>,
}

impl Levels {
    pub fn of(doc: &Doc) -> Self {
        let mut measured = BTreeMap::new();
        let mut units = BTreeMap::new();
        let (mut walls, mut floors) = (Vec::new(), Vec::new());
        for construction in doc.constructions.iter() {
            match &construction.recipe {
                Recipe::Walls(plan) => {
                    for wall in &plan.set.walls {
                        let height = datum(doc, wall);
                        units.insert((construction.id, wall.id.0), height);
                        if wall.cross.foot.is_some() {
                            measured.insert(wall.id.0, height);
                        }
                        walls.push(height);
                    }
                }
                Recipe::Floor(floor) => floors.push(floor.lowest(Surface::Top)),
                Recipe::Stair(stair) => {
                    units.insert((construction.id, stair.number), stair.bottom);
                }
                Recipe::Canopy(canopy) => {
                    units.insert((construction.id, canopy.number), canopy.base);
                }
                Recipe::Railing(railing) => {
                    units.insert((construction.id, railing.number), railing.edge.bottom);
                }
                Recipe::Timberwall(wall) => {
                    units.insert((construction.id, wall.number), wall.base);
                    walls.push(wall.base);
                }
                _ => {}
            }
        }
        walls.sort_by(f64::total_cmp);
        let mut feet: Vec<f64> = Vec::new();
        for foot in walls {
            // Where floors were drawn, a gable that stands on other walls begins no storey.
            let on_floor = floors.iter().any(|top| (foot - top).abs() <= NEAR);
            let is_storey = on_floor || floors.is_empty();
            if feet
                .last()
                .is_none_or(|below| is_storey && foot - below >= APART)
            {
                feet.push(foot);
            }
        }
        if feet.is_empty() {
            feet.push(0.0);
        }
        Self {
            feet,
            units,
            measured,
            owners: doc.constructions.owners(),
        }
    }

    /// In which of them an element is: the uppermost that does not begin over its foot. The foot of a part of a wall is that of the
    /// wall, though its sheets may hang down over the edge of the floor.
    pub fn place(&self, id: ElementId, element: &Element) -> usize {
        let of_unit = self.owners.get(&id).and_then(|unit| self.units.get(unit));
        let foot = of_unit.copied().or_else(|| Some(element.bounds()?.min.z));
        self.at(foot.unwrap_or(0.0))
    }

    /// The uppermost of them that does not begin over this height.
    pub fn at(&self, foot: f64) -> usize {
        let begun = self
            .feet
            .iter()
            .take_while(|level| **level <= foot + ONE_STOREY);
        begun.count().saturating_sub(1)
    }

    /// In which of them a wall is.
    pub fn of_wall(&self, wall: &Wall) -> usize {
        if wall.cross.foot.is_some()
            && let Some(height) = self.measured.get(&wall.id.0)
        {
            return self.at(*height);
        }
        self.at(storey_height(wall))
    }

    /// Those over a storey with a name on which walls stand and none of them has a name, such as the gables over a ground
    /// floor. The storey is there all the same, and what stands in it.
    pub fn nameless(&self, doc: &Doc) -> BTreeSet<usize> {
        let (mut with, mut without) = (BTreeSet::new(), BTreeSet::new());
        for construction in doc.constructions.iter() {
            let mut add = |is_named, level| {
                let levels = if is_named { &mut with } else { &mut without };
                levels.insert(level);
            };
            match &construction.recipe {
                Recipe::Walls(plan) => {
                    for wall in &plan.set.walls {
                        add(!wall.storey.is_empty(), self.of_wall(wall));
                    }
                }
                Recipe::Timberwall(wall) => add(!wall.storey.is_empty(), self.at(wall.base)),
                _ => {}
            }
        }
        let Some(lowest) = with.first().copied() else {
            return BTreeSet::new();
        };
        without.retain(|level| *level > lowest && !with.contains(level));
        without
    }

    /// Whether an element is in one of [`Self::nameless`], or in a level of a drawing without names.
    pub fn is_in(&self, level: usize, id: ElementId, element: &Element) -> bool {
        element.attributes.storey.is_empty() && self.place(id, element) == level
    }

    /// Their names in a language, with the heights.
    pub fn named(&self, language: Language) -> Vec<(String, f64)> {
        let word = t("Storey", "Geschoss").get(language);
        let is_only = self.feet.len() == 1;
        let feet = self.feet.iter().zip(1..);
        feet.map(|(foot, number)| match is_only {
            true => (word.to_owned(), *foot),
            false => (format!("{word} {number}"), *foot),
        })
        .collect()
    }
}

/// The one name that all of them have; none if they differ or there is none.
fn agreed<'a>(mut names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let first = names.next()?;
    names.all(|name| name == first).then_some(first)
}

/// The storey of the walls with their foot at this height, if they agree.
pub(crate) fn at_level(plans: &Plans, z: f64) -> Option<&str> {
    let walls = plans_of(plans).flat_map(|(_, plan)| &plan.set.walls);
    let walls = walls.filter(|wall| !wall.storey.is_empty() && is_in_storey(wall, z, ONE_STOREY));
    agreed(walls.map(|wall| wall.storey.as_str()))
}

/// What is new and has no storey gets the one it stands in: a wall or a stair that of the walls with their
/// foot at its height, a floor that of the walls that carry it. Only if those agree.
pub(crate) fn settle_in(plans: &mut Plans, before: &[&Recipe]) {
    let walls = plans_of(plans).flat_map(|(_, plan)| &plan.set.walls);
    let walls: Vec<_> = walls.filter(|wall| !wall.storey.is_empty()).collect();
    if walls.is_empty() {
        return;
    }
    let known: BTreeSet<(&str, u32)> = before.iter().flat_map(|recipe| recipe.numbers()).collect();
    let at = |z: f64| {
        let level = walls
            .iter()
            .filter(|wall| is_in_storey(wall, z, ONE_STOREY));
        agreed(level.map(|wall| wall.storey.as_str()))
    };
    let mut found: Vec<(u64, u32, String)> = Vec::new();
    for (id, planned) in plans.iter() {
        let own: Vec<(u32, Option<&str>)> = match &planned.recipe {
            Recipe::Walls(plan) => {
                let new = plan.set.walls.iter();
                let new = new.filter(|wall| !known.contains(&("wall", wall.id.0)));
                new.map(|wall| (wall.id.0, at(storey_height(wall))))
                    .collect()
            }
            Recipe::Floor(floor) if !known.contains(&("floor", floor.number)) => {
                let below = supports(plans, floor).into_iter();
                let below: BTreeSet<u32> = below.filter(|s| !s.on_top).map(|s| s.id).collect();
                let below = walls.iter().filter(|wall| below.contains(&wall.id.0));
                vec![(floor.number, agreed(below.map(|wall| wall.storey.as_str())))]
            }
            Recipe::Stair(stair) if !known.contains(&("stair", stair.number)) => {
                vec![(stair.number, at(stair.bottom))]
            }
            Recipe::Canopy(canopy) if !known.contains(&("canopy", canopy.number)) => {
                vec![(canopy.number, at(canopy.base))]
            }
            Recipe::Railing(railing) if !known.contains(&("railing", railing.number)) => {
                vec![(railing.number, at(railing.edge.bottom))]
            }
            Recipe::Timberwall(wall) if !known.contains(&("timberwall", wall.number)) => {
                vec![(wall.number, at(wall.base))]
            }
            _ => Vec::new(),
        };
        let has_one = planned.recipe.storeys();
        for (unit, name) in own
            .into_iter()
            .filter(|(unit, _)| !has_one.contains_key(unit))
        {
            found.extend(name.map(|name| (*id, unit, name.to_owned())));
        }
    }
    for (id, unit, name) in found {
        if let Some(planned) = plans.get_mut(&id) {
            planned.recipe.set_storey(&BTreeSet::from([unit]), &name);
        }
    }
}

/// Whether a copy so much higher or lower is in the storey of what it was copied from.
pub(crate) fn stays_in(higher: f64) -> bool {
    higher.abs() < APART
}

/// Copies in another storey do not have the name of the first one.
pub(crate) fn rename_copies(
    model: &mut Model,
    copies: &[(ElementId, ElementId)],
) -> Result<(), CommandError> {
    for (source, copy) in copies {
        let height = |id: &ElementId| Some(model.element(*id)?.frame.origin().z);
        let Some((was, is)) = height(source).zip(height(copy)) else {
            continue;
        };
        if stays_in(is - was) {
            continue;
        }
        if let Some(element) = model
            .element(*copy)
            .filter(|e| !e.attributes.storey.is_empty())
        {
            let mut element = element.clone();
            element.attributes.storey.clear();
            model.replace_element(*copy, element).map_err(model_error)?;
        }
    }
    Ok(())
}

impl Session {
    /// The elements of the storey that the parameter `storey` names; none if it names none.
    pub(crate) fn in_storey(
        &self,
        args: &Args,
    ) -> Result<Option<BTreeSet<ElementId>>, CommandError> {
        self.parts_of_storey(args.text("storey"))
    }

    /// The same for a name; none if there is no name.
    pub(crate) fn parts_of_storey(
        &self,
        name: Option<&str>,
    ) -> Result<Option<BTreeSet<ElementId>>, CommandError> {
        let wanted = name.map(str::trim);
        let Some(wanted) = wanted.filter(|wanted| !wanted.is_empty()) else {
            return Ok(None);
        };
        let doc = self.history.state();
        let elements = doc.model.elements();
        let own = elements.filter(|(_, element)| is_same(&element.attributes.storey, wanted));
        let own: BTreeSet<ElementId> = own.map(|(id, _)| id).collect();
        if !own.is_empty() {
            return Ok(Some(own));
        }
        let all: Vec<String> = storeys(doc).into_iter().map(|(name, _)| name).collect();
        let wanted = shorten(wanted);
        Err(if all.is_empty() {
            bad(
                "storey",
                "no timber says in which storey it is; `storey` names them",
                "Noch steht bei keinem Holz ein Geschoss; „geschoss“ benennt sie",
            )
        } else {
            let all = all.join(", ");
            bad(
                "storey",
                format!("there is no storey {wanted}, only: {all}"),
                format!("Ein Geschoss „{wanted}“ gibt es nicht, nur: „{all}“"),
            )
        })
    }

    fn storey_name(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let name = need(given(args, "name")?, "name")?;
        let title = Message::new("Name the storey", "Geschoss benennen");
        self.edit(title, None, move |doc, outcome| {
            let owners = doc.constructions.owners();
            let mut units: BTreeMap<u64, BTreeSet<u32>> = BTreeMap::new();
            let mut loose = BTreeSet::new();
            for id in ids {
                match owners.get(&id) {
                    Some((construction, unit)) => {
                        units.entry(*construction).or_default().insert(*unit);
                    }
                    None => {
                        loose.insert(id);
                    }
                }
            }
            // One storey is written in one way: like that of the timbers that are not meant here.
            let is_meant = |id: &ElementId| match owners.get(id) {
                Some((construction, unit)) => units
                    .get(construction)
                    .is_some_and(|own| own.contains(unit)),
                None => loose.contains(id),
            };
            let same = {
                let others = doc.model.elements().filter(|(id, _)| !is_meant(id));
                let mut others = others.map(|(_, element)| &element.attributes.storey);
                others.find(|own| is_same(own, &name)).cloned()
            };
            let name = same.unwrap_or(name);
            let mut plans = doc.constructions.plans();
            let mut words = Vec::new();
            for (id, units) in &units {
                if let Some(planned) = plans.get_mut(id) {
                    let names = units.iter().map(|unit| planned.recipe.unit_name(*unit));
                    words.extend(names.map(|name| (name.en, name.de)));
                    planned.recipe.set_storey(units, &name);
                }
            }
            for id in &loose {
                let element = doc.model.element(*id).cloned();
                let mut element = need(element, "elements")?;
                element.attributes.storey.clone_from(&name);
                doc.model
                    .replace_element(*id, element)
                    .map_err(model_error)?;
            }
            if !units.is_empty() {
                rework(doc, Change::to(plans), &mut outcome.notes)?;
            }
            if !loose.is_empty() {
                let count = loose.len();
                words.push((
                    format!("{count} loose {}", plural(count, "timber", "timbers")),
                    format!(
                        "{count} {}",
                        plural(count, "einzelnes Holz", "einzelne Hölzer")
                    ),
                ));
            }
            let (en, de) = named(words.into_iter());
            outcome.notes.push(if name.is_empty() {
                Message::new(
                    format!("In no storey: {en}."),
                    format!("In keinem Geschoss: {de}."),
                )
            } else {
                Message::new(format!("{name}: {en}."), format!("{name}: {de}."))
            });
            outcome.value = json!({ "storey": name });
            Ok(())
        })
    }
}
