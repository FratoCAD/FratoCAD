//! `load.plan` and its relatives: which element goes on which lorry, so that the crane takes them off in the order in
//! which they are put up. A plan is a proposal that somebody changes; nothing in it moves by itself. How the elements
//! are packed is in `loads/packing.rs`. Specification: `docs/specs/loads.md`.

mod list;
mod look;
mod packing;
mod plan;
mod sheet;

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, ParamSpec,
    plural,
};
use frato_timber::ElementId;

use crate::commands::refused;
use crate::element_list::Cargo;
use crate::elements::PieceOf;
use crate::floor_plan::Surface;
use crate::modules::Module;
use crate::params::{Args, bad, need, shorten};
use crate::recipe::Recipe;
use crate::session::Session;
use crate::sheets::{LANGUAGES, ORIENTATION, PAPERS};
use crate::specs::{ELEMENTS, choice, p, spec, t};
use crate::storey_names::Levels;
use crate::u_value::is_inner;
pub(crate) use list::LOAD_LIST;
use look::called;
pub(crate) use look::listed;
use packing::{Item, Rules, place_lying, propose};
pub(crate) use plan::LoadPlan;
use plan::{Known, Loaded, USUAL, check_rules, shipped, vehicle_named, vehicles_of};
pub(crate) use sheet::LoadAsk;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "load.plan" => session.load_plan(args),
        "load.move" => session.load_move(args),
        "load.delete" => session.load_delete(args),
        "load.sheets" => session.load_sheets(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, _| match id {
        "load.plan" => session.need_elements(),
        _ if session.history.state().loads.is_empty() => Err(CommandError::NotAvailable(no_plan())),
        _ => Ok(()),
    },
};

/// Two levels nearer to each other than this are one, in mm.
const LEVEL: f64 = 300.0;

pub(crate) fn no_plan() -> Message {
    Message::new(
        "There is no load plan yet. “loadplan” makes one.",
        "Es gibt noch keinen Verladeplan. „verladen“ macht einen.",
    )
}

static SIDES: [frato_command::Choice; 2] = [
    choice("left", "Left", "Links"),
    choice("right", "Right", "Rechts"),
];

const NUMBERS: &str = "numbers";

const fn count(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Count, Fallback::Optional)
}

const fn words(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Text, Fallback::Optional)
}

static SPECS: &[CommandSpec] = &[
    spec(
        "load.plan",
        t("loadplan", "verladen"),
        t("Load plan", "Verladeplan"),
        t(
            "Proposes which elements go on which lorry, all of them or the chosen ones, so that the crane takes them off in the order in which they are put up: storey by storey outer walls, inner walls and the floor above, the roof last. Walls stand on both sides of a frame, floors and roofs lie on each other. What fits on no lorry gets a load of its own. A new plan takes the place of the old one.",
            "Schlägt vor, welche Elemente auf welchen Lkw kommen, alle oder die gewählten, sodass der Kran sie in der Reihenfolge abnimmt, in der sie aufgestellt werden: Geschoss für Geschoss Außenwände, Innenwände und die Decke darüber, zuletzt das Dach. Wände stehen auf beiden Seiten eines Gestells, Decken und Dächer liegen aufeinander. Was auf keinen Lkw passt, bekommt eine eigene Ladung. Ein neuer Plan ersetzt den alten.",
        ),
        CommandGroup::List,
        None,
        &[
            ELEMENTS,
            words(
                NUMBERS,
                "Only these elements, by number (for example 3 5 1-2)",
                "Nur diese Elemente, nach Nummer (zum Beispiel 3 5 1-2)",
            ),
            words(
                "order",
                "Put up first, by number (for example 3 5 1-2); the others follow as usual",
                "Zuerst aufgestellt, nach Nummer (zum Beispiel 3 5 1-2); die anderen folgen wie üblich",
            ),
            words(
                "vehicle",
                "Usual lorry, by its name",
                "Üblicher Lkw, mit seinem Namen",
            ),
            words(
                "vehicles",
                "All lorries (name, length x width x height of the platform, payload in kg; next one)",
                "Alle Lkw (Name, Länge x Breite x Höhe der Ladefläche, Nutzlast in kg; nächster)",
            ),
            p(
                "battens",
                "Battens between two layers, height",
                "Hölzer zwischen zwei Lagen, Höhe",
                ParamKind::Length,
                Fallback::Number(USUAL.battens),
            ),
            p(
                "frame",
                "Width of the frame in the middle",
                "Breite des Gestells in der Mitte",
                ParamKind::Length,
                Fallback::Number(USUAL.frame),
            ),
            p(
                "difference",
                "Say it if one side is heavier by more than (kg)",
                "Melden, wenn eine Seite schwerer ist um mehr als (kg)",
                ParamKind::Number,
                Fallback::Number(USUAL.difference),
            ),
            p(
                "keep",
                "Keep the loads as they are and take over what has changed",
                "Ladungen so lassen und nur die Änderungen übernehmen",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
        ],
    ),
    spec(
        "load.move",
        t("loadmove", "umladen"),
        t("Move in the load plan", "Im Verladeplan umladen"),
        t(
            "Puts an element on another load, side or place. A load one higher than the last is a new one. What does not fit then is said, and it stays where you put it.",
            "Setzt ein Element auf eine andere Ladung, Seite oder Stelle. Eine Ladung mehr als bisher ist eine neue. Was dann nicht passt, wird gemeldet, und es bleibt, wo du es hinsetzt.",
        ),
        CommandGroup::List,
        None,
        &[
            p(
                "element",
                "Number of the element",
                "Nummer des Elements",
                ParamKind::Count,
                Fallback::Required,
            ),
            count(
                "load",
                "On load (without it the same one)",
                "Auf Ladung (ohne Angabe dieselbe)",
            ),
            p(
                "side",
                "Side of the frame in the direction of travel",
                "Seite des Gestells in Fahrtrichtung",
                ParamKind::Choice(&SIDES),
                Fallback::Optional,
            ),
            count(
                "place",
                "Place on this side; 1 comes off first",
                "Stelle auf dieser Seite; 1 kommt zuerst herunter",
            ),
        ],
    ),
    spec(
        "load.delete",
        t("loaddelete", "ladunglöschen"),
        t("Delete a load", "Ladung löschen"),
        t(
            "Takes one load out of the load plan, or the whole plan. The elements stay in the drawing.",
            "Nimmt eine Ladung aus dem Verladeplan oder den ganzen Plan. Die Elemente bleiben in der Zeichnung.",
        ),
        CommandGroup::List,
        None,
        &[count(
            "load",
            "Load (without it the whole plan)",
            "Ladung (ohne Angabe der ganze Plan)",
        )],
    ),
    spec(
        "load.sheets",
        t("loadsheets", "ladeblätter"),
        t("Sheets of the loads", "Ladeblätter"),
        t(
            "Draws a sheet for every load, from the side, from the rear and from above, with the numbers, sizes and weights of the elements, the sum and the centre of gravity. As PDF, or as SVG or DXF with one file for each load.",
            "Zeichnet für jede Ladung ein Blatt, von der Seite, von hinten und von oben, mit Nummern, Maßen und Gewichten der Elemente, der Summe und dem Schwerpunkt. Als PDF, oder als SVG oder DXF mit einer Datei je Ladung.",
        ),
        CommandGroup::List,
        None,
        &[
            p(
                "path",
                "File (.pdf, .svg or .dxf)",
                "Datei (.pdf, .svg oder .dxf)",
                ParamKind::Path,
                Fallback::Required,
            ),
            count("load", "Only this load", "Nur diese Ladung"),
            p(
                "paper",
                "Paper",
                "Papier",
                ParamKind::Choice(&PAPERS),
                Fallback::Optional,
            ),
            ORIENTATION,
            p(
                "language",
                "Language of the sheets",
                "Sprache der Blätter",
                ParamKind::Choice(&LANGUAGES),
                Fallback::Optional,
            ),
        ],
    ),
];

/// The numbers in `3 5 1-4`, as far as they are among `known`.
fn order_of(param: &str, text: &str, known: &BTreeSet<u32>) -> Result<Vec<u32>, CommandError> {
    let missing = |word: &str| {
        let word = shorten(word);
        bad(
            param,
            format!("{word:?} is no element of this plan; numbers look like 3 5 1-4"),
            format!("„{word}“ ist kein Element dieses Plans; Nummern sehen aus wie 3 5 1-4"),
        )
    };
    let number = |word: &str| -> Result<u32, CommandError> {
        let number = word.parse().ok().filter(|number| known.contains(number));
        number.ok_or_else(|| missing(word))
    };
    let mut order: Vec<u32> = Vec::new();
    let mut seen = BTreeSet::new();
    let words = text.split(|c: char| c.is_whitespace() || c == ',' || c == ';');
    for word in words.filter(|word| !word.is_empty()) {
        let all: Vec<u32> = match word.split_once(['-', '–']) {
            None => vec![number(word)?],
            Some((from, to)) => {
                let (from, to) = (number(from)?, number(to)?);
                let own = known.range(from.min(to)..=from.max(to)).copied();
                if from <= to {
                    own.collect()
                } else {
                    own.rev().collect()
                }
            }
        };
        order.extend(all.into_iter().filter(|number| seen.insert(*number)));
    }
    Ok(order)
}

fn nothing_to_load() -> CommandError {
    refused(
        "There is no element to load: no wall with studs, no floor and no roof in elements.",
        "Es gibt kein Element zum Verladen: keine Wand mit Ständern, keine Decke und kein Dach in Elementen.",
    )
}

/// What cannot be said together with `keep`, as it is for a new plan. A rule that the plan has already changes nothing.
fn check_keep(args: &Args, plan: &LoadPlan) -> Result<(), CommandError> {
    let is_other = |name: &str| {
        let now = match name {
            "battens" => plan.rules.battens,
            "frame" => plan.rules.frame,
            "difference" => plan.rules.difference,
            _ => return true,
        };
        args.number(name).is_none_or(|own| (own - now).abs() > 1e-6)
    };
    let mut names = args.names();
    names.retain(|name| *name != "keep" && args.given(name) && is_other(name));
    if names.is_empty() {
        return Ok(());
    }
    let names = names.join(", ");
    Err(bad(
        "keep",
        format!("leaves the loads as they are, so it takes no other value; leave out: {names}"),
        format!(
            "Die Ladungen bleiben, wie sie sind, dazu passt keine andere Angabe; lass weg: {names}"
        ),
    ))
}

impl Session {
    /// When each element is put up, by its key: the storey, what it is there, and its number. Roofs come last.
    fn turns(&self) -> BTreeMap<String, (bool, usize, u8, u32)> {
        let doc = self.history.state();
        let levels = Levels::of(doc);
        let turn = |(home, element): (
            &crate::constructions::Construction,
            &crate::elements::BuiltElement,
        )| {
            let number = doc.element_numbers.get(&element.key).unwrap_or(u32::MAX);
            let (is_roof, level, kind) = match (element.of, &home.recipe) {
                (PieceOf::Roof(_), _) => (true, 0, 0),
                (PieceOf::Wall(own), Recipe::Walls(plan)) => {
                    let wall = plan.set.walls.iter().find(|wall| wall.id.0 == own);
                    let level = wall.map_or(0, |wall| levels.of_wall(wall));
                    (false, level, 1 + u8::from(wall.is_some_and(is_inner)))
                }
                (_, Recipe::Floor(floor)) => {
                    let level = levels.at(floor.lowest(Surface::Top));
                    let foot = levels.feet.get(level).copied().unwrap_or_default();
                    // Walls stand on it, or it lies on the last ones.
                    let is_under = (foot - floor.lowest(Surface::Top)).abs() <= LEVEL
                        || floor.lowest(Surface::Top) < foot;
                    (false, level, if is_under { 0 } else { 3 })
                }
                _ => (false, levels.at(element.hang.origin.z), 3),
            };
            (element.key.clone(), (is_roof, level, kind, number))
        };
        self.pieces().map(turn).collect()
    }

    fn load_plan(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let rules = Rules {
            battens: args.number("battens").unwrap_or(USUAL.battens),
            frame: args.number("frame").unwrap_or(USUAL.frame),
            difference: args.number("difference").unwrap_or(USUAL.difference),
        };
        check_rules(rules)?;
        if args.flag("keep") == Some(true) {
            check_keep(args, &self.history.state().loads)?;
            if let Some(reason) = crate::floor_limits::loaded(self.history.state()) {
                return Err(CommandError::Refused(reason));
            }
            return self.keep_loads(&self.cargo()?);
        }
        let (all, mut skipped) = self.cargo_and_skipped()?;
        if all.is_empty() && skipped.is_empty() {
            let note = self.history.state().purchases().1;
            return Err(note.map_or_else(nothing_to_load, |why| {
                CommandError::Refused(self.with_kit_note(why))
            }));
        }
        let before = self.history.state().loads.known.len();
        let vehicles = match args.text("vehicles") {
            Some(text) if !text.trim().is_empty() => vehicles_of(text)?,
            _ => match &self.usual_vehicles {
                Some(text) => vehicles_of(text)?,
                None => shipped(self.csv.language),
            },
        };
        let mut vehicles = vehicles;
        if let Some(name) = args.text("vehicle").filter(|own| !own.trim().is_empty()) {
            let at = vehicle_named(&vehicles, name)?;
            let usual = vehicles.remove(at);
            vehicles.insert(0, usual);
        }
        let there = all.len() + skipped.len();
        let meant: BTreeSet<ElementId> = args
            .elements("elements")
            .unwrap_or_default()
            .iter()
            .copied()
            .collect();
        let mut numbers: BTreeSet<u32> = all.iter().map(|own| own.number).collect();
        numbers.extend(skipped.iter().map(|own| own.number));
        let named = order_of(NUMBERS, args.text(NUMBERS).unwrap_or_default(), &numbers)?;
        // Who types numbers means these, whatever is selected.
        let is_meant = |number, parts: &BTreeSet<ElementId>| match named.as_slice() {
            [] => meant.is_empty() || !parts.is_disjoint(&meant),
            named => named.contains(&number),
        };
        skipped.retain(|own| is_meant(own.number, &own.parts));
        let omitted = look::only_auxiliary(&skipped);
        let mut cargo: Vec<Cargo> = all
            .into_iter()
            .filter(|own| is_meant(own.number, &own.parts))
            .collect();
        let selected: BTreeMap<_, _> = cargo
            .iter()
            .map(|own| (own.key.as_str(), own.weight.is_ok()))
            .collect();
        let barred: BTreeMap<String, Message> = self
            .pieces()
            .filter_map(|own| {
                let is_weighed = *selected.get(own.1.key.as_str())?;
                let why = crate::floor_limits::loading(own, is_weighed)?;
                Some((own.1.key.clone(), why))
            })
            .collect();
        if cargo.is_empty() {
            return Err(omitted.map_or_else(nothing_to_load, CommandError::Refused));
        }
        let mut numbers: BTreeSet<u32> = cargo.iter().map(|own| own.number).collect();
        numbers.extend(skipped.iter().map(|own| own.number));
        let typed = order_of("order", args.text("order").unwrap_or_default(), &numbers)?;
        let turns = self.turns();
        cargo.sort_by_cached_key(|own| {
            let typed = typed.iter().position(|number| *number == own.number);
            (typed.unwrap_or(usize::MAX), turns.get(&own.key).copied())
        });
        let meant = cargo.len() + skipped.len();
        let mut reasons = Vec::new();
        cargo.retain(|own| {
            let why = barred.get(&own.key);
            reasons.extend(why.map(|why| (own.number, why)));
            why.is_none()
        });
        let barred = look::barred(&reasons);
        // Whether a lorry can carry it is anybody's guess. Who knows better puts it on by hand.
        let (cargo, unweighed): (Vec<Cargo>, Vec<Cargo>) =
            cargo.into_iter().partition(|own| own.weight.is_ok());
        let left_out = look::left_out(&unweighed);
        if cargo.is_empty() {
            let all = [left_out, barred, omitted].into_iter().flatten();
            let why = all.reduce(|mut why, more| {
                why.en.push_str(&format!(" {}", more.en));
                why.de.push_str(&format!(" {}", more.de));
                why
            });
            return Err(why.map_or_else(nothing_to_load, CommandError::Refused));
        }
        let mut storeys: Vec<Option<(bool, usize)>> = Vec::new();
        let items = cargo.iter().map(|own| {
            let storey = turns
                .get(&own.key)
                .map(|(is_roof, level, ..)| (*is_roof, *level));
            let known = storeys.iter().position(|other| *other == storey);
            let storey = known.unwrap_or_else(|| {
                storeys.push(storey);
                storeys.len() - 1
            });
            Item {
                storey,
                ..own.item()
            }
        });
        let items: Vec<Item> = items.collect();
        let key = |at: usize| cargo.get(at).map(|own| own.key.clone());
        let loads = propose(&items, &vehicles, rules).into_iter();
        let loads = loads.filter_map(|load| {
            Some(Loaded {
                vehicle: vehicles.get(load.vehicle)?.clone(),
                lies: load.lies,
                sides: load
                    .sides
                    .map(|side| side.into_iter().filter_map(key).collect()),
            })
        });
        let known = cargo.iter().enumerate();
        let plan = LoadPlan {
            rules,
            loads: loads.collect(),
            known: known
                .map(|(turn, own)| (own.key.clone(), Known::of(own, turn)))
                .collect(),
            is_for_all: meant == there,
        };
        let (count, own) = (plan.loads.len(), cargo.len());
        let mut outcome = self.set_loads(t("Load plan", "Verladeplan").into(), plan, &cargo)?;
        outcome.notes.insert(
            0,
            Message::new(
                format!(
                    "{count} {} with {own} of {there} elements. “list layout=loads” writes the list, “loadsheets” draws them.",
                    plural(count, "load", "loads"),
                ),
                format!(
                    "{count} {} mit {own} von {there} Elementen. „verladeliste“ schreibt die Liste, „ladeblätter“ zeichnet sie.",
                    plural(count, "Ladung", "Ladungen"),
                ),
            ),
        );
        if let Some(omitted) = omitted {
            outcome.notes.insert(1, omitted);
        }
        if let Some(left_out) = left_out {
            outcome.notes.insert(1, left_out);
        }
        if let Some(barred) = barred {
            outcome.notes.insert(1, barred);
        }
        if own < before {
            outcome.notes.insert(
                1,
                Message::new(
                    format!("The plan before this one had {before} elements. Undo brings it back."),
                    format!("Der Plan davor hatte {before} Elemente. Rückgängig holt ihn zurück."),
                ),
            );
        }
        outcome.notes.push(look::no_proof());
        Ok(outcome)
    }

    /// Takes over how the elements are now, and leaves every one where it is.
    fn keep_loads(&mut self, all: &[Cargo]) -> Result<Outcome, CommandError> {
        let mut plan = self.history.state().loads.clone();
        if plan.is_empty() {
            return Err(CommandError::Refused(no_plan()));
        }
        let there: BTreeMap<&str, &Cargo> = all.iter().map(|own| (own.key.as_str(), own)).collect();
        for load in &mut plan.loads {
            for side in &mut load.sides {
                side.retain(|key| there.contains_key(key.as_str()));
            }
        }
        plan.tidy();
        for (key, known) in &mut plan.known {
            if let Some(own) = there.get(key.as_str()) {
                *known = Known::of(own, known.turn);
            }
        }
        self.set_loads(t("Load plan", "Verladeplan").into(), plan, all)
    }

    /// Stores the plan as one step and says what is to be said of it.
    fn set_loads(
        &mut self,
        name: Message,
        plan: LoadPlan,
        cargo: &[Cargo],
    ) -> Result<Outcome, CommandError> {
        let now = plan.now(cargo, !self.history.state().building.is_empty());
        let (value, mut notes) = (now.value(), now.notes());
        notes.extend(self.history.state().purchases().1);
        notes.extend(self.kit_note());
        if !now.loads.is_empty() {
            notes.push(look::weights(&now.loads));
        }
        let mut outcome = self.edit(name, None, move |doc, _| {
            doc.loads = plan;
            Ok(())
        })?;
        outcome.value = value;
        outcome.notes.extend(notes);
        Ok(outcome)
    }

    fn load_move(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let number = need(args.count("element"), "element")?;
        let cargo = self.cargo()?;
        let mut plan = self.history.state().loads.clone();
        let own = cargo.iter().find(|own| own.number as usize == number);
        let own = own.ok_or_else(|| {
            bad(
                "element",
                format!("there is no element {number}"),
                format!("Ein Element {number} gibt es nicht"),
            )
        })?;
        let key = &own.key;
        let from = plan.loads.iter().enumerate().find_map(|(at, load)| {
            let mut sides = load.sides.iter();
            let side = sides.position(|side| side.contains(key))?;
            Some((at, side))
        });
        let count = plan.loads.len();
        let to = match (args.count("load"), from) {
            (Some(load), _) if (1..=count + 1).contains(&load) => load - 1,
            (Some(load), _) => {
                return Err(bad(
                    "load",
                    format!(
                        "there are {count} loads; {} would be a new one, not {load}",
                        count + 1
                    ),
                    format!(
                        "Es gibt {count} Ladungen; {} wäre eine neue, nicht {load}",
                        count + 1
                    ),
                ));
            }
            (None, Some((at, _))) => at,
            (None, None) => {
                return Err(bad(
                    "load",
                    format!("element {number} is on no load yet, so say on which one it goes"),
                    format!(
                        "Element {number} ist noch auf keiner Ladung, also sag, auf welche es kommt"
                    ),
                ));
            }
        };
        if to == count {
            let like = from.and_then(|(at, _)| plan.loads.get(at));
            let like = like
                .or(plan.loads.first())
                .ok_or(CommandError::NotAvailable(no_plan()))?;
            plan.loads.push(Loaded {
                vehicle: like.vehicle.clone(),
                lies: own.lies,
                sides: Default::default(),
            });
        }
        let turn = match plan.known.get(key) {
            Some(known) => known.turn,
            None => self.turn_for(key, &mut plan),
        };
        let turns: BTreeMap<String, usize> = plan
            .known
            .iter()
            .map(|(key, known)| (key.clone(), known.turn))
            .collect();
        for load in &mut plan.loads {
            for side in &mut load.sides {
                side.retain(|other| other != key);
            }
        }
        let load = plan
            .loads
            .get_mut(to)
            .ok_or(CommandError::NotAvailable(no_plan()))?;
        if load.lies != own.lies {
            let [who_en, who_de] = called(own.number, &own.name);
            return Err(if own.lies {
                refused(
                    format!(
                        "{who_en} lies on a lorry, and on load {} walls stand.",
                        to + 1
                    ),
                    format!(
                        "{who_de} wird liegend gefahren, und auf Ladung {} stehen Wände.",
                        to + 1
                    ),
                )
            } else {
                refused(
                    format!(
                        "{who_en} stands on a lorry, and on load {} elements lie.",
                        to + 1
                    ),
                    format!(
                        "{who_de} wird stehend gefahren, und auf Ladung {} liegen Elemente.",
                        to + 1
                    ),
                )
            });
        }
        let known: BTreeMap<&str, &Cargo> =
            cargo.iter().map(|own| (own.key.as_str(), own)).collect();
        let weight = |side: &Vec<String>| -> f64 {
            let own = side.iter().filter_map(|key| known.get(key.as_str())?.kg());
            own.sum()
        };
        let vehicle = load.vehicle.clone();
        let side = match (args.choice("side"), from) {
            (Some(_), _) if own.lies => {
                return Err(bad(
                    "side",
                    "is for walls; what lies has no sides",
                    "Eine Seite gibt es nur bei Wänden; was liegt, hat keine",
                ));
            }
            (Some(side), _) => usize::from(side == "right"),
            (None, _) if own.lies => 0,
            (None, Some((at, side))) if at == to => side,
            _ => {
                let [left, right] = &load.sides;
                usize::from(weight(right) < weight(left))
            }
        };
        let side = load
            .sides
            .get_mut(side)
            .ok_or(CommandError::NotAvailable(no_plan()))?;
        let turn_of = |other: &String| turns.get(other).copied().unwrap_or(usize::MAX);
        let place = match args.count("place") {
            Some(place) => (place - 1).min(side.len()),
            // Where the plan would have put it.
            None if own.lies => {
                // What is no longer in the drawing takes no room, but keeps its place.
                let there = side.iter().enumerate().filter_map(|(at, other)| {
                    let cargo = known.get(other.as_str())?;
                    Some((at, (turn_of(other), cargo.item())))
                });
                let (places, there): (Vec<usize>, Vec<(usize, Item)>) = there.unzip();
                let place = place_lying(&vehicle, plan.rules, &there, (turn, own.item()));
                places.get(place).copied().unwrap_or(side.len())
            }
            None => {
                let mut others = side.iter();
                let place = others.position(|other| turn < turn_of(other));
                place.unwrap_or(side.len())
            }
        };
        side.insert(place, key.clone());
        plan.known
            .entry(key.clone())
            .or_insert_with(|| Known::of(own, turn));
        plan.tidy();
        let is_same = plan == self.history.state().loads;
        let after = plan.loads.len();
        let mut outcome = self.set_loads(
            t("Move in the load plan", "Im Verladeplan umladen").into(),
            plan,
            &cargo,
        )?;
        // What is to be said of its load comes first: a window shows a few notes only.
        let loads = &self.history.state().loads.loads;
        if let Some(at) = loads
            .iter()
            .position(|load| load.keys().any(|other| other == key))
        {
            let own = format!("Load {}:", at + 1);
            outcome.notes.sort_by_key(|note| !note.en.starts_with(&own));
        }
        if let Err(none) = &own.weight {
            outcome.notes.push(none.whole());
        }
        if is_same {
            let [en, de] = called(own.number, &own.name);
            outcome.notes.insert(
                0,
                Message::new(
                    format!("{en} is there already, nothing has changed."),
                    format!("{de} ist schon dort, es hat sich nichts geändert."),
                ),
            );
        }
        // One that is new and one that is empty cancel each other out.
        if from.is_some() && after < count.max(to + 1) {
            outcome.notes.insert(
                0,
                Message::new(
                    "A load without elements is gone; those after it have moved up by one number.",
                    "Eine Ladung ohne Elemente ist weg; die danach sind um eine Nummer aufgerückt.",
                ),
            );
        }
        Ok(outcome)
    }

    /// When an element that the plan does not know yet is put up: before the first one that comes after it in a new plan.
    fn turn_for(&self, key: &str, plan: &mut LoadPlan) -> usize {
        let turns = self.turns();
        let own = turns.get(key);
        let later = plan
            .known
            .iter()
            .filter(|(other, _)| turns.get(*other) > own);
        let first = later.map(|(_, known)| known.turn).min();
        if let Some(first) = first {
            for known in plan.known.values_mut() {
                if known.turn >= first {
                    known.turn = known.turn.saturating_add(1);
                }
            }
        }
        let last = plan.known.values().map(|known| known.turn).max();
        first.unwrap_or_else(|| last.map_or(0, |last| last.saturating_add(1)))
    }

    fn load_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let mut plan = self.history.state().loads.clone();
        let Some(load) = args.count("load") else {
            return self.edit(
                t("Delete the load plan", "Verladeplan löschen").into(),
                None,
                |doc, _| {
                    doc.loads = LoadPlan::default();
                    Ok(())
                },
            );
        };
        let count = plan.loads.len();
        if !(1..=count).contains(&load) {
            return Err(no_load(load, count));
        }
        plan.loads.remove(load - 1);
        plan.tidy();
        if plan.is_empty() {
            plan = LoadPlan::default();
        }
        let cargo = self.cargo()?;
        self.set_loads(t("Delete a load", "Ladung löschen").into(), plan, &cargo)
    }
}

fn no_load(load: usize, count: usize) -> CommandError {
    bad(
        "load",
        format!("there is no load {load}; there are {count}"),
        format!("Eine Ladung {load} gibt es nicht; es sind {count}"),
    )
}

/// What is wrong with the lorries of the settings, if anything.
pub fn check_vehicles(text: &str) -> Result<(), Message> {
    match vehicles_of(text) {
        Err(CommandError::BadParameter { message, .. }) => Err(message),
        Err(CommandError::Refused(why)) => Err(why),
        Err(_) => Err(Message::new("cannot be read", "Das lässt sich nicht lesen")),
        Ok(_) => Ok(()),
    }
}

impl Session {
    /// The lorries that a load plan takes when nobody types any. What cannot be read is not used.
    pub fn set_usual_vehicles(&mut self, text: Option<&str>) {
        let text = text.filter(|text| check_vehicles(text).is_ok());
        self.usual_vehicles = text.map(str::to_owned);
    }
}
