//! What a load plan is worth today: where everything is, what does not fit, and what has changed since it was made.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{CommandError, Language, Message, Text, number};
use serde_json::{Value, json};

use super::packing::{Flaw, HIGHEST, Item, Stowed, Trouble, Vehicle, covered, stow};
use super::plan::{Known, LoadPlan, Loaded};
use crate::element_list::Cargo;
use crate::lifting_points::{Gaps, both};
use crate::lists::MOST_NAMED;
use crate::session::Session;
use crate::specs::t;

const BOTH: [Language; 2] = [Language::English, Language::German];
/// Sizes and weights that differ by less are the same, in mm and kg.
const SAME: f64 = 1.0;

/// One load as it would be with the elements of today.
pub(super) struct LoadNow<'a> {
    pub own: &'a Loaded,
    /// In the order of the places in [`Stowed`].
    pub cargo: Vec<&'a Cargo>,
    /// Without the weight of what is not known: then the sums are the least it can be, and nothing is said of the centre
    /// of gravity.
    pub stowed: Stowed,
    /// The numbers of the elements whose weight is not known.
    pub unweighed: Vec<u32>,
    /// One of its elements fits on this lorry in no way.
    pub is_special: bool,
    pub remarks: Vec<Message>,
}

pub(super) struct PlanNow<'a> {
    pub loads: Vec<LoadNow<'a>>,
    /// What is no longer as it was planned.
    pub changes: Vec<Message>,
}

impl Cargo {
    /// What it weighs in kg, if that is known.
    pub(super) fn kg(&self) -> Option<f64> {
        self.weight.as_ref().ok().copied()
    }

    pub(super) fn item(&self) -> Item {
        Item {
            size: self.size,
            weight: self.kg().unwrap_or_default(),
            centre: self.centre,
            lies: self.lies,
            storey: 0,
        }
    }
}

/// `Wand 1 / 2 (Nr. 5)`, in English and in German.
pub(super) fn called(number: u32, name: &str) -> [String; 2] {
    ["No.", "Nr."].map(|word| format!("{name} ({word} {number})"))
}

/// Numbers in a row, the first of many.
pub(crate) fn listed(all: &[u32], language: Language) -> String {
    let first = all.iter().take(MOST_NAMED).map(u32::to_string);
    let mut text = first.collect::<Vec<_>>().join(", ");
    let more = all.len().saturating_sub(MOST_NAMED);
    if more > 0 {
        text += &match language {
            Language::English => format!(" and {more} more"),
            Language::German => format!(" und {more} weitere"),
        };
    }
    text
}

pub(super) fn only_auxiliary(skipped: &[crate::element_list::AuxiliaryElement]) -> Option<Message> {
    let first = skipped.first()?;
    let [en, de] = if skipped.len() == 1 {
        called(first.number, &first.name)
    } else {
        let numbers: Vec<_> = skipped.iter().map(|own| own.number).collect();
        BOTH.map(|language| listed(&numbers, language))
    };
    Some(Message::new(
        format!("Not loaded because all parts are auxiliary: {en}."),
        format!("Nicht verladen, weil alle Teile Hilfshölzer sind: {de}."),
    ))
}

/// What a new plan puts on no lorry, as nobody knows what it weighs, and why that is so for the first of it. None if there
/// is nothing.
pub(super) fn left_out(unweighed: &[Cargo]) -> Option<Message> {
    let first = unweighed.first()?;
    let why = first.weight.as_ref().err()?.whole();
    let mut numbers: Vec<u32> = unweighed.iter().map(|own| own.number).collect();
    numbers.sort_unstable();
    let [en, de] = BOTH.map(|language| listed(&numbers, language));
    let [who_en, who_de] = called(first.number, &first.name);
    let all = Message::new(
        format!(
            "Put on no lorry, as the weight is not known: {en}. {who_en}: {}",
            why.en
        ),
        format!(
            "Auf keinen Lkw gestellt, weil das Gewicht nicht bekannt ist: {de}. {who_de}: {}",
            why.de
        ),
    );
    Some(match why.next {
        Some(next) => all.going_on(*next),
        None => all,
    })
}

/// The elements that cannot be loaded yet, and why, the first of them.
pub(super) fn barred(reasons: &[(u32, &Message)]) -> Option<Message> {
    let mut numbers: Vec<u32> = reasons.iter().map(|(number, _)| *number).collect();
    numbers.sort_unstable();
    let [en, de] = BOTH.map(|language| {
        let few = reasons.iter().take(MOST_NAMED);
        let why = few.map(|(_, why)| why.get(language)).collect::<Vec<_>>();
        (listed(&numbers, language), why.join(" "))
    });
    (!reasons.is_empty()).then(|| {
        Message::new(
            format!("Put on no lorry: {}. {}", en.0, en.1),
            format!("Auf keinen Lkw gestellt: {}. {}", de.0, de.1),
        )
    })
}

/// What does not fit, with the measure and what is allowed.
fn say(flaw: &Flaw, who: Option<&Cargo>, lies: bool, is_least: bool) -> Message {
    let [en, de] = BOTH.map(|language| {
        let shown = |value: f64| number(value, 0, language);
        (shown(flaw.is), shown(flaw.most))
    });
    let who = who.map(|own| called(own.number, &own.name));
    match (flaw.kind, who) {
        (Trouble::Length, who) => {
            let [who_en, who_de] = who.unwrap_or_default();
            Message::new(
                format!("{who_en} is {} long, the platform {}.", en.0, en.1),
                format!("{who_de} ist {} lang, die Ladefläche {}.", de.0, de.1),
            )
        }
        (Trouble::Width, Some([who_en, who_de])) => Message::new(
            format!("{who_en} is {} wide, {} are allowed.", en.0, en.1),
            format!("{who_de} ist {} breit, erlaubt sind {}.", de.0, de.1),
        ),
        (Trouble::Width, None) => Message::new(
            format!(
                "What stands on one side is {} thick together, beside the frame there are {}.",
                en.0, en.1
            ),
            format!(
                "Was auf einer Seite steht, ist zusammen {} dick, neben dem Gestell sind {} Platz.",
                de.0, de.1
            ),
        ),
        (Trouble::Height, Some([who_en, who_de])) if !lies => Message::new(
            format!(
                "{who_en} is {} high, {} are allowed on this platform.",
                en.0, en.1
            ),
            format!(
                "{who_de} ist {} hoch, auf dieser Ladefläche sind {} erlaubt.",
                de.0, de.1
            ),
        ),
        (Trouble::Height, _) => Message::new(
            format!(
                "The stack is {} high, {} are allowed on this platform.",
                en.0, en.1
            ),
            format!(
                "Der Stapel ist {} hoch, auf dieser Ladefläche sind {} erlaubt.",
                de.0, de.1
            ),
        ),
        (Trouble::Weight, _) => {
            let [least_en, least_de] = if is_least {
                ["at least ", "mindestens "]
            } else {
                [""; 2]
            };
            Message::new(
                format!(
                    "The load weighs {least_en}{} kg, the payload is {} kg.",
                    en.0, en.1
                ),
                format!(
                    "Die Ladung wiegt {least_de}{} kg, die Nutzlast ist {} kg.",
                    de.0, de.1
                ),
            )
        }
        (Trouble::Overhang, who) => {
            let [who_en, who_de] = who.unwrap_or_default();
            Message::new(
                format!("{who_en} is much longer or wider than what it lies on."),
                format!("{who_de} ist viel länger oder breiter als das, worauf es liegt."),
            )
        }
    }
}

impl LoadNow<'_> {
    /// By how much one side is heavier. None for what lies, and if something of it is not known.
    pub fn weight_difference(&self) -> Option<f64> {
        let [left, right] = self.stowed.sides;
        let is_known = !self.own.lies && self.unweighed.is_empty();
        is_known.then(|| (left - right).abs())
    }

    /// What it weighs in kg, or what it weighs at least if something of it is not known. None if nothing is.
    pub fn kg(&self) -> Option<f64> {
        (self.unweighed.len() < self.cargo.len()).then_some(self.stowed.weight)
    }

    /// From the headboard. None if something of the weight is not known.
    pub fn centre(&self) -> Option<f64> {
        let centre = self.stowed.centre;
        centre.filter(|_| self.unweighed.is_empty())
    }

    /// `1 234 kg`, `at least 1 234 kg`, or that it is not known. `side` means one of the two alone.
    pub fn said_weight(&self, side: Option<usize>, language: Language) -> String {
        let own = self.stowed.spots.iter();
        let own = own.filter(|spot| side.is_none_or(|side| spot.side == side));
        let own = own.filter_map(|spot| self.cargo.get(spot.item));
        let known: Vec<bool> = own.map(|own| own.weight.is_ok()).collect();
        let weight = match side {
            Some(side) => self.stowed.sides.get(side).copied().unwrap_or_default(),
            None => self.stowed.weight,
        };
        let weight = format!("{} kg", number(weight, 0, language));
        if known.iter().all(|is_known| *is_known) {
            weight
        } else if known.contains(&true) {
            format!("{} {weight}", t("at least", "mindestens").get(language))
        } else {
            t("weight not known", "Gewicht nicht bekannt")
                .get(language)
                .to_owned()
        }
    }

    pub fn vehicle(&self) -> &Vehicle {
        &self.own.vehicle
    }

    fn value(&self, number: usize) -> Value {
        let spots = self.stowed.spots.iter().zip(self.places());
        let elements = spots.filter_map(|(spot, place)| {
            let own = self.cargo.get(spot.item)?;
            let side = match (self.own.lies, spot.side) {
                (true, _) => "lying",
                (_, 0) => "left",
                _ => "right",
            };
            Some(json!({
                "number": own.number, "element": own.name, "side": side, "place": place,
                "row": spot.row + 1, "at": spot.at.map(f64::round), "size": spot.size.map(f64::round),
                "weight": own.kg(),
            }))
        });
        let [left, right] = self.stowed.sides;
        json!({
            "load": number,
            "vehicle": self.vehicle().name,
            "lies": self.own.lies,
            "special": self.is_special,
            "weight": self.kg(),
            "weight_is_least": !self.unweighed.is_empty(),
            "left": if self.own.lies { Value::Null } else { json!(left) },
            "right": if self.own.lies { Value::Null } else { json!(right) },
            "centre": self.centre().map(f64::round),
            "height": self.stowed.height.round(),
            "elements": elements.collect::<Vec<_>>(),
            "remarks": self.remarks.iter().map(|own| own.en.clone()).collect::<Vec<_>>(),
        })
    }

    /// The place of each spot on its side, from 1: the first one comes off first.
    pub fn places(&self) -> Vec<usize> {
        let mut last = [0usize; 2];
        let spots = self.stowed.spots.iter();
        spots
            .map(|spot| {
                let place = last.get_mut(spot.side);
                place.map_or(0, |place| {
                    *place += 1;
                    *place
                })
            })
            .collect()
    }
}

impl PlanNow<'_> {
    pub fn value(&self) -> Value {
        let loads = (1..).zip(&self.loads);
        let changes = self.changes.iter().map(|own| own.en.clone());
        json!({
            "loads": loads.map(|(number, load)| load.value(number)).collect::<Vec<_>>(),
            "changes": changes.collect::<Vec<_>>(),
        })
    }

    /// All that is to be said, that of a load with its number.
    pub fn notes(&self) -> Vec<Message> {
        let loads = (1..).zip(&self.loads);
        let of_loads = loads.flat_map(|(number, load): (usize, _)| {
            let own = load.remarks.iter();
            own.map(move |own| {
                Message::new(
                    format!("Load {number}: {}", own.en),
                    format!("Ladung {number}: {}", own.de),
                )
            })
        });
        let changes = self.changes.iter().cloned();
        changes.chain(of_loads).collect()
    }
}

fn load_now<'a>(
    plan: &LoadPlan,
    own: &'a Loaded,
    there: &BTreeMap<&str, &'a Cargo>,
) -> LoadNow<'a> {
    let mut cargo: Vec<&Cargo> = Vec::new();
    let sides = own.sides.each_ref().map(|side| {
        let mut places = Vec::new();
        for key in side {
            if let Some(element) = there.get(key.as_str()) {
                places.push(cargo.len());
                cargo.push(element);
            }
        }
        places
    });
    let items: Vec<Item> = cargo.iter().map(|own| own.item()).collect();
    let stowed = stow(&own.vehicle, plan.rules, own.lies, &sides, &items);
    let is_special = (0..items.len()).any(|at| {
        let alone = [vec![at], Vec::new()];
        let alone = stow(&own.vehicle, plan.rules, own.lies, &alone, &items);
        !alone.flaws.is_empty()
    });
    let light = cargo.iter().filter(|own| own.weight.is_err());
    let unweighed: Vec<u32> = light.map(|own| own.number).collect();
    let mut remarks: Vec<Message> = Vec::new();
    if !unweighed.is_empty() {
        remarks.push(both(|language| {
            let numbers = listed(&unweighed, language);
            let weight = number(stowed.weight, 0, language);
            let least = unweighed.len() < cargo.len();
            match (language, least) {
                (Language::English, true) => format!(
                    "At least {weight} kg: the weight is not known of No. {numbers}, so the payload cannot be checked."
                ),
                (Language::English, false) => {
                    format!("The weight is not known of No. {numbers}, so the payload cannot be checked.")
                }
                (Language::German, true) => format!(
                    "Mindestens {weight} kg: Nicht bekannt ist das Gewicht von Nr. {numbers}, also lässt sich die Nutzlast nicht prüfen."
                ),
                (Language::German, false) => format!(
                    "Nicht bekannt ist das Gewicht von Nr. {numbers}, also lässt sich die Nutzlast nicht prüfen."
                ),
            }
        }));
    }
    if is_special {
        remarks.push(Message::new(
            "Special transport: it does not fit on this lorry.",
            "Sondertransport: Es passt nicht auf diesen Lkw.",
        ));
    }
    remarks.extend(stowed.flaws.iter().map(|flaw| {
        let who = flaw.item.and_then(|at| cargo.get(at)).copied();
        say(flaw, who, own.lies, !unweighed.is_empty())
    }));
    // The same is said once.
    let mut said: Vec<Message> = Vec::new();
    for own in remarks {
        if !said.contains(&own) {
            said.push(own);
        }
    }
    let mut remarks = said;
    let [left, right] = stowed.sides;
    let is_known = unweighed.is_empty();
    let is_uneven = !own.lies && is_known && (left - right).abs() > plan.rules.difference;
    if is_uneven {
        let [en, de] = BOTH.map(|language| [left, right].map(|weight| number(weight, 0, language)));
        remarks.push(Message::new(
            format!(
                "{} kg stand on the left and {} kg on the right.",
                en[0], en[1]
            ),
            format!("Links stehen {} kg, rechts {} kg.", de[0], de[1]),
        ));
    }
    let numbers =
        |own: &mut dyn Iterator<Item = &Cargo>| -> Vec<u32> { own.map(|own| own.number).collect() };
    let turn = |at: usize| cargo.get(at).map_or(usize::MAX, |own| plan.turn(own));
    let hidden = covered(&stowed, turn);
    let hidden = numbers(&mut hidden.iter().filter_map(|at| cargo.get(*at)).copied());
    if !hidden.is_empty() {
        let [en, de] = BOTH.map(|language| listed(&hidden, language));
        remarks.push(Message::new(
            format!("Put up earlier than something that comes off before: {en}."),
            format!("Kommt früher dran als etwas, das vorher vom Lkw muss: {de}."),
        ));
    }
    LoadNow {
        own,
        cargo,
        stowed,
        unweighed,
        is_special,
        remarks,
    }
}

/// Size and weight in words.
fn measures(size: [f64; 3], weight: Option<f64>, language: Language) -> String {
    let size = size.map(|own| number(own, 0, language));
    let weight = weight.map_or("?".to_owned(), |own| number(own, 0, language));
    format!("{}, {weight} kg", size.join(" × "))
}

fn is_changed(known: &Known, now: &Cargo) -> bool {
    let is_other = |(a, b): (&f64, &f64)| (a - b).abs() > SAME;
    let weights = (known.weight, now.kg());
    let is_heavier = match weights {
        (Some(a), Some(b)) => is_other((&a, &b)),
        (a, b) => a.is_some() != b.is_some(),
    };
    is_heavier || known.size.iter().zip(&now.size).any(is_other)
}

impl LoadPlan {
    /// The plan with the elements as they are now.
    pub(super) fn now<'a>(&'a self, cargo: &'a [Cargo], marked: bool) -> PlanNow<'a> {
        let there: BTreeMap<&str, &Cargo> =
            cargo.iter().map(|own| (own.key.as_str(), own)).collect();
        let loads = self.loads.iter().map(|own| load_now(self, own, &there));
        let mut loads: Vec<LoadNow<'_>> = loads.collect();
        self.compare_loads(&mut loads);
        PlanNow {
            loads,
            changes: self.changes(cargo, &there, marked),
        }
    }

    fn turn(&self, own: &Cargo) -> usize {
        let known = self.known.get(&own.key);
        known.map_or(usize::MAX, |known| known.turn)
    }

    /// The lorries come one after the other. So what is put up before something on an earlier one comes too late.
    fn compare_loads(&self, loads: &mut [LoadNow<'_>]) {
        // The latest turn on this load and all before it, and whether the load is a special transport.
        let mut latest: Vec<(usize, bool)> = Vec::new();
        for load in loads {
            let mut late: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
            for own in &load.cargo {
                let turn = self.turn(own);
                let before = latest.partition_point(|(latest, _)| *latest <= turn);
                if before < latest.len() {
                    late.entry(before).or_default().push(own.number);
                }
            }
            let remarks = late.iter().map(|(before, numbers)| {
                let [en, de] = BOTH.map(|language| listed(numbers, language));
                let number = before + 1;
                let is_special = latest.get(*before).is_some_and(|(_, own)| *own);
                if load.is_special || is_special {
                    Message::new(
                        format!("Put up earlier than something on load {number}: {en}. Both lorries are needed at once."),
                        format!("Kommt früher dran als etwas auf Ladung {number}: {de}. Beide Lkw müssen gleichzeitig da sein."),
                    )
                } else {
                    Message::new(
                        format!("Put up earlier than something on load {number}: {en}."),
                        format!("Kommt früher dran als etwas auf Ladung {number}: {de}."),
                    )
                }
            });
            // Before the measures, as a sheet has room for a few remarks only.
            let at = usize::from(load.is_special) + usize::from(!load.unweighed.is_empty());
            let remarks: Vec<Message> = remarks.collect();
            load.remarks.splice(at..at, remarks);
            let own = load.cargo.iter().map(|own| self.turn(own)).max();
            let last = latest.last().map(|(latest, _)| *latest);
            latest.push((own.max(last).unwrap_or(0), load.is_special));
        }
    }

    fn changes(
        &self,
        cargo: &[Cargo],
        there: &BTreeMap<&str, &Cargo>,
        marked: bool,
    ) -> Vec<Message> {
        let mut changes = Vec::new();
        let (mut gone, mut renamed) = (Vec::new(), Vec::new());
        let mut other = 0usize;
        for (key, known) in &self.known {
            let Some(now) = there.get(key.as_str()) else {
                gone.push(known.number);
                continue;
            };
            if now.number != known.number {
                renamed.push(format!("{} → {}", known.number, now.number));
            }
            if is_changed(known, now) {
                other += 1;
                if other > MOST_NAMED {
                    continue;
                }
                let [who_en, who_de] = called(now.number, &now.name);
                let [en, de] = BOTH.map(|language| {
                    let before = measures(known.size, known.weight, language);
                    (before, measures(now.size, now.kg(), language))
                });
                changes.push(Message::new(
                    format!(
                        "{who_en} was {} when it was planned and is {} now.",
                        en.0, en.1
                    ),
                    format!("{who_de} war beim Planen {} und ist jetzt {}.", de.0, de.1),
                ));
            }
        }
        if let more @ 1.. = other.saturating_sub(MOST_NAMED) {
            changes.push(Message::new(
                format!("{more} more elements have changed."),
                format!("{more} weitere Elemente haben sich geändert."),
            ));
        }
        if !gone.is_empty() {
            gone.sort_unstable();
            let [en, de] = BOTH.map(|language| listed(&gone, language));
            changes.push(if marked {
                Message::new(
                    format!("No longer to load (existing, demolished or removed): {en}."),
                    format!("Nicht mehr zu verladen (Bestand, Abbruch oder entfernt): {de}."),
                )
            } else {
                Message::new(
                    format!("Planned, but no longer in the drawing: {en}."),
                    format!("Geplant, aber nicht mehr in der Zeichnung: {de}."),
                )
            });
        }
        if !renamed.is_empty() {
            let more = renamed.len() > MOST_NAMED;
            renamed.truncate(MOST_NAMED);
            let all = renamed.join(", ") + if more { ", …" } else { "" };
            changes.push(Message::new(
                format!("Elements with another number: {all}."),
                format!("Elemente mit anderer Nummer: {all}."),
            ));
        }
        changes.extend(self.missing(cargo));
        changes
    }

    /// The elements that a plan for all of them has on no load.
    pub(super) fn missing(&self, cargo: &[Cargo]) -> Option<Message> {
        let missing = cargo
            .iter()
            .filter(|own| self.is_for_all && !self.known.contains_key(&own.key));
        let mut missing: Vec<u32> = missing.map(|own| own.number).collect();
        missing.sort_unstable();
        (!missing.is_empty()).then(|| {
            let [en, de] = BOTH.map(|language| listed(&missing, language));
            Message::new(
                format!("On no load: {en}."),
                format!("Auf keiner Ladung: {de}."),
            )
        })
    }
}

/// What the plan is not. It is said wherever the plan is given out.
pub(super) fn no_proof() -> Message {
    let [en, de] = BOTH.map(|language| number(HIGHEST, 0, language));
    Message::new(
        format!(
            "Planning aid by usual limits (2.55 m wide, {en} mm high with the platform), no proof that the load is secured. Have it checked by a professional before work begins. Axle loads, permits and lashing are up to the haulier."
        ),
        format!(
            "Planungshilfe nach üblichen Grenzen (2,55 m breit, {de} mm hoch mit Ladefläche), kein Nachweis der Ladungssicherung. Vor der Ausführung von einer Fachperson prüfen lassen. Achslasten, Genehmigungen und Verzurren sind Sache der Spedition."
        ),
    )
}

/// The basis of the figures, once for the loads being handed out together.
pub(super) fn basis<'a>(loads: impl IntoIterator<Item = &'a LoadNow<'a>>) -> [Message; 2] {
    [weights(loads), no_proof()]
}

/// What the weights of these loads leave out, and what in them is estimated.
pub(super) fn weights<'a>(loads: impl IntoIterator<Item = &'a LoadNow<'a>>) -> Message {
    let (mut text, loose) = weight_lines(loads);
    if let Some(loose) = loose {
        text.en.push_str(&format!(" {}.", loose.en));
        text.de.push_str(&format!(" {}.", loose.de));
    }
    text
}

pub(super) fn weight_lines<'a>(
    loads: impl IntoIterator<Item = &'a LoadNow<'a>>,
) -> (Message, Option<Message>) {
    let mut gaps = Gaps::default();
    let (mut has_battens, mut has_frame) = (false, false);
    for load in loads {
        has_battens |= load.own.lies;
        has_frame |= !load.own.lies;
        for own in &load.cargo {
            gaps.add(&own.gaps);
        }
    }
    let named = |all: &[(bool, Text)], language| -> Vec<String> {
        let all = all.iter().filter(|(is_there, _)| *is_there);
        all.map(|(_, own)| own.get(language).to_owned()).collect()
    };
    let missing = [
        (true, t("screws", "Schrauben")),
        (true, t("fittings", "Beschläge")),
        (
            has_battens,
            t("battens between the layers", "Hölzer zwischen den Lagen"),
        ),
        (has_frame, t("the frame", "Gestell")),
        (
            gaps.is_unsaid,
            t(
                "insulation between the timbers",
                "Dämmung zwischen den Hölzern",
            ),
        ),
        (
            gaps.has_later,
            t(
                "windows and doors that are put in later",
                "später eingebaute Fenster und Türen",
            ),
        ),
        (gaps.has_roof_windows, t("roof windows", "Dachfenster")),
        (
            gaps.left_out.len() > MOST_NAMED,
            t("further layers", "weitere Schichten"),
        ),
    ];
    let guessed = [
        (gaps.has_fitted, t("windows and doors", "Fenster und Türen")),
        (
            gaps.has_guessed,
            t("parts without a solid", "Teile ohne Körper"),
        ),
    ];
    let mut layers: BTreeSet<&String> = gaps.left_out.iter().take(MOST_NAMED).collect();
    // The names of layers are the user's own and may say the same as a word here.
    layers.retain(|own| {
        !missing
            .iter()
            .any(|(_, word)| [word.en, word.de].contains(&own.as_str()))
    });
    let loose = gaps.loose.note(&mut BTreeSet::new());
    let summary = both(|language| {
        let mut without = named(&missing, language);
        without.extend(layers.iter().map(|own| (*own).clone()));
        without.extend(gaps.dormers(language));
        let without = without.join(", ");
        let guessed = named(&guessed, language).join(", ");
        match (language, guessed.is_empty()) {
            (Language::English, true) => format!("Weights without: {without}."),
            (Language::English, false) => {
                format!("Weights without: {without}; estimated in them: {guessed}.")
            }
            (Language::German, true) => format!("Gewichte ohne: {without}."),
            (Language::German, false) => {
                format!("Gewichte ohne: {without}; darin geschätzt: {guessed}.")
            }
        }
    });
    (summary, loose)
}

impl Session {
    /// The elements for a plan. Without a plan there is nothing to weigh.
    pub(super) fn cargo_of_plan(&self) -> Result<Vec<Cargo>, CommandError> {
        if self.history.state().loads.is_empty() {
            return Ok(Vec::new());
        }
        self.cargo()
    }
}
