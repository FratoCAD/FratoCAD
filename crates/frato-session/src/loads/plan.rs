//! The load plan as the drawing keeps it: which element is where, by its key, and what it was like when somebody
//! planned it. Everything else is worked out from the elements as they are now.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{CommandError, Language, Text};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::packing::{HIGHEST, Rules, Vehicle};
use crate::element_list::Cargo;
use crate::params::{bad, shorten};
use crate::specs::t;

/// Most loads and most elements that a plan holds.
const MOST: usize = 10_000;
/// Longest key or name in a file, in characters.
const LONGEST: usize = 200;
/// Most kinds of vehicles.
const MOST_VEHICLES: usize = 20;
/// Longest name of a vehicle.
const LONGEST_NAME: usize = 40;

/// The vehicles that everybody has: a usual flat trailer first, then a short lorry.
const SHIPPED: [(Text, [f64; 4]); 2] = [
    (
        t("Trailer", "Auflieger"),
        [13_600.0, 2480.0, 1200.0, 24_000.0],
    ),
    (
        t("Short lorry", "Kurzer Lkw"),
        [7000.0, 2480.0, 1200.0, 10_000.0],
    ),
];

/// One lorry with what is on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Loaded {
    pub vehicle: Vehicle,
    #[serde(default)]
    pub lies: bool,
    /// The keys of the elements in the order in which they come off, left and right; what lies is on the first side.
    pub sides: [Vec<String>; 2],
}

impl Loaded {
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.sides.iter().flatten()
    }

    pub fn is_empty(&self) -> bool {
        self.sides.iter().all(Vec::is_empty)
    }
}

/// What an element was like when it was planned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Known {
    pub number: u32,
    pub name: String,
    pub size: [f64; 3],
    #[serde(default)]
    pub weight: Option<f64>,
    /// When it is put up, counted from 0.
    pub turn: usize,
}

impl Known {
    pub fn of(cargo: &Cargo, turn: usize) -> Self {
        Self {
            number: cargo.number,
            name: cargo.name.clone(),
            size: cargo.size,
            weight: cargo.kg(),
            turn,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct LoadPlan {
    pub rules: Rules,
    pub loads: Vec<Loaded>,
    pub known: BTreeMap<String, Known>,
    /// It was made for all elements, so one that is on no load is missing.
    #[serde(default)]
    pub is_for_all: bool,
}

impl Default for LoadPlan {
    fn default() -> Self {
        Self {
            rules: USUAL,
            loads: Vec::new(),
            known: BTreeMap::new(),
            is_for_all: false,
        }
    }
}

pub(super) const USUAL: Rules = Rules {
    battens: 80.0,
    frame: 400.0,
    difference: 1000.0,
};

/// What is wrong with the rules, by the name of the parameter.
pub(super) fn check_rules(rules: Rules) -> Result<(), CommandError> {
    if !(0.0..=1000.0).contains(&rules.battens) {
        return Err(bad(
            "battens",
            "lie between 0 and 1000 mm",
            "Die Hölzer zwischen den Lagen sind 0 bis 1000 mm hoch",
        ));
    }
    if !(0.0..=1500.0).contains(&rules.frame) {
        return Err(bad(
            "frame",
            "lies between 0 and 1500 mm",
            "Das Gestell in der Mitte ist 0 bis 1500 mm breit",
        ));
    }
    if !(0.0..=100_000.0).contains(&rules.difference) {
        return Err(bad(
            "difference",
            "lies between 0 and 100000 kg",
            "Der Unterschied zwischen den Seiten liegt zwischen 0 und 100000 kg",
        ));
    }
    Ok(())
}

impl Vehicle {
    fn is_sound(&self) -> bool {
        let is_named = !self.name.trim().is_empty()
            && self.name.chars().count() <= LONGEST_NAME
            && !self.name.contains(char::is_control);
        is_named
            && (1000.0..=40_000.0).contains(&self.length)
            && (1000.0..=6000.0).contains(&self.width)
            && (0.0..=HIGHEST - 500.0).contains(&self.height)
            && (1.0..=200_000.0).contains(&self.payload)
    }

    /// Its name. A delivered one that nobody has changed is called as in this language, whichever it was planned in.
    pub fn title(&self, language: Language) -> &str {
        let sizes = [self.length, self.width, self.height, self.payload];
        let mut shipped = SHIPPED.iter();
        let shipped = shipped.find(|(name, own)| {
            *own == sizes && (is_same(name.en, &self.name) || is_same(name.de, &self.name))
        });
        shipped.map_or(&self.name, |(name, _)| name.get(language))
    }
}

pub(super) fn shipped(language: Language) -> Vec<Vehicle> {
    let all = SHIPPED.iter();
    all.map(|(name, [length, width, height, payload])| Vehicle {
        name: name.get(language).to_owned(),
        length: *length,
        width: *width,
        height: *height,
        payload: *payload,
    })
    .collect()
}

/// `Auflieger 13600x2480x1200 24000; Kurzer Lkw 7000x2480x1200 10000`: name, length, width and height of the platform,
/// and the payload.
pub(crate) fn vehicles_of(text: &str) -> Result<Vec<Vehicle>, CommandError> {
    let wrong = |own: &str| {
        let own = shorten(own);
        bad(
            "vehicles",
            format!(
                "{own:?} is no lorry like \"Trailer 13600x2480x1200 24000\": a name, then length (1000 to 40000), width (1000 to 6000) and height (0 to 3500) of the platform in mm, then the payload in kg (1 to 200000)"
            ),
            format!(
                "„{own}“ ist kein Lkw wie „Auflieger 13600x2480x1200 24000“: ein Name, dann Länge (1000 bis 40000), Breite (1000 bis 6000) und Höhe (0 bis 3500) der Ladefläche in mm, dann die Nutzlast in kg (1 bis 200000)"
            ),
        )
    };
    let mut all: Vec<Vehicle> = Vec::new();
    let lorries = text.split([';', '\n']).map(str::trim);
    for own in lorries.filter(|own| !own.is_empty()) {
        let own_words = own.strip_suffix("kg").unwrap_or(own).trim();
        let read = || {
            let (rest, payload) = own_words.rsplit_once(char::is_whitespace)?;
            let (name, sizes) = rest.trim().rsplit_once(char::is_whitespace)?;
            let sizes: Vec<f64> = sizes
                .split(['x', 'X', '×'])
                .map(|size| size.parse().ok())
                .collect::<Option<_>>()?;
            let [length, width, height] = *sizes.as_slice() else {
                return None;
            };
            let vehicle = Vehicle {
                name: name.trim().to_owned(),
                length,
                width,
                height,
                payload: payload.parse().ok()?,
            };
            vehicle.is_sound().then_some(vehicle)
        };
        let vehicle = read().ok_or_else(|| wrong(own))?;
        if all.iter().any(|other| is_same(&other.name, &vehicle.name)) {
            let name = &vehicle.name;
            return Err(bad(
                "vehicles",
                format!("{name:?} is there twice"),
                format!("„{name}“ steht zweimal da"),
            ));
        }
        all.push(vehicle);
    }
    if all.is_empty() || all.len() > MOST_VEHICLES {
        return Err(bad(
            "vehicles",
            format!("takes 1 to {MOST_VEHICLES} lorries with a semicolon between them"),
            format!("Es können 1 bis {MOST_VEHICLES} Lkw sein, mit einem Semikolon dazwischen"),
        ));
    }
    Ok(all)
}

fn is_same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The place of the lorry with this name, or of the only one whose name begins like that.
pub(super) fn vehicle_named(all: &[Vehicle], name: &str) -> Result<usize, CommandError> {
    let shipped = |at: usize| {
        let (own, _) = SHIPPED.get(at)?;
        let vehicle = all.get(at)?;
        // The delivered ones are known by both names.
        let is_shipped = is_same(own.en, &vehicle.name) || is_same(own.de, &vehicle.name);
        is_shipped.then_some([own.en, own.de])
    };
    let names = |at: usize, own: &Vehicle| {
        let shipped = shipped(at).into_iter().flatten().map(str::to_owned);
        std::iter::once(own.name.clone())
            .chain(shipped)
            .collect::<Vec<_>>()
    };
    let mut whole = all.iter().enumerate();
    let whole = whole.find(|(at, own)| names(*at, own).iter().any(|own| is_same(own, name)));
    if let Some((at, _)) = whole {
        return Ok(at);
    }
    let start = name.trim().to_lowercase();
    let begins = |own: &String| own.to_lowercase().starts_with(&start);
    let like: Vec<usize> = (all.iter().enumerate())
        .filter(|(at, own)| !start.is_empty() && names(*at, own).iter().any(begins))
        .map(|(at, _)| at)
        .collect();
    if let [only] = like.as_slice() {
        return Ok(*only);
    }
    let known: Vec<&str> = all.iter().map(|own| own.name.as_str()).collect();
    let (name, known) = (shorten(name), known.join(", "));
    Err(bad(
        "vehicle",
        format!("there is no lorry {name:?}; there are: {known}"),
        format!("Einen Lkw „{name}“ gibt es nicht; es gibt: {known}"),
    ))
}

impl LoadPlan {
    pub fn is_empty(&self) -> bool {
        self.loads.is_empty()
    }

    pub fn to_file(&self) -> Value {
        if self.is_empty() {
            return Value::Null;
        }
        serde_json::to_value(self).unwrap_or_default()
    }

    /// What of a file makes sense. A load that cannot be is left out, and an element is on one load only.
    pub fn from_file(value: &Value) -> Self {
        let Ok(mut plan) = Self::deserialize(value) else {
            return Self::default();
        };
        if check_rules(plan.rules).is_err() {
            plan.rules = USUAL;
        }
        let is_text = |text: &String| text.chars().count() <= LONGEST;
        plan.known.retain(|key, own| {
            let is_sound = |size: &f64| (0.0..=1e6).contains(size);
            let is_weight = own.weight.is_none_or(|own| (0.0..=1e7).contains(&own));
            is_text(key) && is_text(&own.name) && own.size.iter().all(is_sound) && is_weight
        });
        for own in plan.known.values_mut() {
            own.turn = own.turn.min(MOST);
        }
        while plan.known.len() > MOST {
            plan.known.pop_last();
        }
        plan.loads.truncate(MOST);
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for load in &mut plan.loads {
            if load.lies {
                let [first, second] = &mut load.sides;
                first.append(second);
            }
            for side in &mut load.sides {
                side.retain(|key| plan.known.contains_key(key) && seen.insert(key.clone()));
            }
        }
        let is_sound = |load: &Loaded| load.vehicle.is_sound() && !load.is_empty();
        plan.loads.retain(is_sound);
        plan.tidy();
        plan
    }

    /// Forgets loads without elements, and elements that are on no load.
    pub fn tidy(&mut self) {
        self.loads.retain(|load| !load.is_empty());
        let there: BTreeSet<&String> = self.loads.iter().flat_map(Loaded::keys).collect();
        self.known.retain(|key, _| there.contains(key));
    }
}
