//! What new constructions are made of when nobody says otherwise. The user sets it once, for all drawings.
//!
//! Every kind is a set of values with one table, [`Usual::RULES`] and [`Usual::WORDS`], which is the one place that lists
//! them: the commands, the file and the settings go by it. A set is only read when something new is made, so what is
//! there never changes with it.

use frato_command::{Fallback, Language, Message, ParamKind, ParamSpec, Text, number};
use serde_json::{Value, json};

use crate::canopy_rules::CanopyRules;
use crate::roof_plan::is_word;
use crate::session::Session;
use crate::specs::{p, t};
use crate::timberwall_rules::TimberwallRules;
use crate::usual_buildings::{UsualElements, UsualFloors, UsualRoofs, UsualWalls};
use crate::usual_stairs::{UsualRailings, UsualStairs};
use crate::usual_workshop::{
    UsualBraces, UsualFasteners, UsualMaterials, UsualPanels, UsualTenons,
};
use crate::walls::length;

/// One number of a set.
pub struct Rule<T> {
    /// Of the row in the settings.
    pub id: &'static str,
    /// Of the parameter in the commands: the id, or what stands behind its dot.
    pub name: &'static str,
    pub label: Text,
    /// One short sentence for the settings.
    pub help: Text,
    /// Less and more than this is refused.
    pub least: f64,
    pub most: f64,
    /// `mm` or `kg`.
    pub unit: &'static str,
    /// Zero is for any, although it is less than the least.
    is_open: bool,
    slot: fn(&mut T) -> &mut f64,
}

/// One word or text of a set.
pub struct Word<T> {
    pub id: &'static str,
    pub name: &'static str,
    pub label: Text,
    pub help: Text,
    /// The text as it is kept, or why it is none.
    read: fn(&str) -> Result<String, Message>,
    slot: fn(&mut T) -> &mut String,
}

const fn behind_dot(id: &'static str) -> &'static str {
    let (mut rest, mut at) = (id.as_bytes(), 0);
    while let [first, others @ ..] = rest {
        at += 1;
        if *first == b'.' {
            return id.split_at(at).1;
        }
        rest = others;
    }
    id
}

pub(crate) const fn rule<T>(
    id: &'static str,
    [en, de]: [&'static str; 2],
    [help, hilfe]: [&'static str; 2],
    (least, most): (f64, f64),
    slot: fn(&mut T) -> &mut f64,
) -> Rule<T> {
    Rule {
        id,
        name: behind_dot(id),
        label: t(en, de),
        help: t(help, hilfe),
        least,
        most,
        unit: "mm",
        is_open: false,
        slot,
    }
}

pub(crate) const fn word<T>(
    id: &'static str,
    [en, de]: [&'static str; 2],
    [help, hilfe]: [&'static str; 2],
    read: fn(&str) -> Result<String, Message>,
    slot: fn(&mut T) -> &mut String,
) -> Word<T> {
    Word {
        id,
        name: behind_dot(id),
        label: t(en, de),
        help: t(help, hilfe),
        read,
        slot,
    }
}

/// The name of a material.
pub(crate) fn material(text: &str) -> Result<String, Message> {
    let text = text.trim();
    if is_word(text) {
        return Ok(text.to_owned());
    }
    Err(Message::new(
        "The name of the material cannot be used.",
        "Der Name des Materials ist unbrauchbar.",
    ))
}

impl<T> Rule<T> {
    /// Zero is for any.
    pub(crate) const fn or_any(mut self) -> Self {
        self.is_open = true;
        self
    }

    pub(crate) const fn in_kg(mut self) -> Self {
        self.unit = "kg";
        self
    }

    /// The parameter in the commands.
    pub const fn param(&self) -> ParamSpec {
        let (en, de) = (self.label.en, self.label.de);
        if !matches!(self.unit.as_bytes(), b"kg") {
            return length(self.name, en, de);
        }
        p(self.name, en, de, ParamKind::Number, Fallback::Optional)
    }

    fn check(&self, value: f64) -> Result<(), Message> {
        if (self.least..=self.most).contains(&value) || self.is_open && value == 0.0 {
            return Ok(());
        }
        // Beyond a million it is a slip in a file, and written out it would fill the message.
        let is_huge = value.abs() >= 1e6;
        let say = |language: Language| {
            let [is, least, most] =
                [value, self.least, self.most].map(|own| number(own, 1, language));
            let is = if is_huge {
                t("this number", "Diese Zahl").get(language).to_owned()
            } else {
                format!("{is} {}", self.unit)
            };
            [is, least, most]
        };
        let ([is, least, most], [ist, von, bis]) = (say(Language::English), say(Language::German));
        let (label, unit) = (self.label, self.unit);
        Err(Message::new(
            format!(
                "{}: {is} is not between {least} and {most} {unit}.",
                label.en
            ),
            format!(
                "{}: {ist} liegt nicht zwischen {von} und {bis} {unit}.",
                label.de
            ),
        ))
    }
}

impl<T> Word<T> {
    /// The parameter in the commands.
    pub const fn param(&self) -> ParamSpec {
        let (en, de) = (self.label.en, self.label.de);
        p(self.name, en, de, ParamKind::Text, Fallback::Optional)
    }
}

/// A set of usual values. Every one is a usual measure and no proof of strength.
pub trait Usual: Clone + Default + PartialEq + 'static {
    /// The numbers, in the order in which people read them.
    const RULES: &'static [Rule<Self>];

    /// The words, in the same way.
    const WORDS: &'static [Word<Self>];

    /// Whether the values go together, each of them within its limits.
    fn fits(&self) -> Result<(), Message>;

    fn of(all: &UsualValues) -> &Self;

    fn of_mut(all: &mut UsualValues) -> &mut Self;

    /// Some values stand for others too, as long as nobody names them. So the number of this name was named, or is `usual` again.
    fn named(&mut self, _name: &str, _is_usual: bool) {}

    /// Changes the number of this name. False if there is none.
    fn set(&mut self, name: &str, value: f64) -> bool {
        let rule = Self::RULES.iter().find(|rule| rule.name == name);
        if let Some(rule) = rule {
            *(rule.slot)(self) = value;
            self.named(name, false);
        }
        rule.is_some()
    }

    /// The value of this name.
    fn get(&self, name: &str) -> Option<Value> {
        let mut own = self.clone();
        if let Some(rule) = Self::RULES.iter().find(|rule| rule.name == name) {
            return Some(json!(*(rule.slot)(&mut own)));
        }
        let word = Self::WORDS.iter().find(|word| word.name == name)?;
        Some(json!(*(word.slot)(&mut own)))
    }

    /// The same with another value under this name; refused if it is none or out of its limits.
    fn changed(&self, name: &str, value: &Value) -> Result<Self, Message> {
        let mut own = self.clone();
        let word = Self::WORDS.iter().find(|word| word.name == name);
        let is_taken = match (word, value) {
            (Some(word), Value::String(text)) => {
                *(word.slot)(&mut own) = (word.read)(text)?;
                true
            }
            (Some(_), _) => false,
            _ => value.as_f64().is_some_and(|value| own.set(name, value)),
        };
        if !is_taken {
            let rule = Self::RULES.iter().find(|rule| rule.name == name);
            let label = rule.map(|rule| rule.label).or(word.map(|word| word.label));
            let of = |language| label.map_or(name, |label| label.get(language));
            return Err(Message::new(
                format!("{}: this cannot be used.", of(Language::English)),
                format!("{}: Das ist nicht brauchbar.", of(Language::German)),
            ));
        }
        own.named(name, own.get(name) == Self::default().get(name));
        own.check()?;
        Ok(own)
    }

    /// Whether every value is within its limits. A file may hold anything.
    fn check(&self) -> Result<(), Message> {
        let mut own = self.clone();
        for rule in Self::RULES {
            rule.check(*(rule.slot)(&mut own))?;
        }
        for word in Self::WORDS {
            (word.read)((word.slot)(&mut own))?;
        }
        self.fits()
    }

    /// The names of all values and what they are, words behind numbers.
    fn values(&self) -> Vec<(&'static str, Value)> {
        let numbers = Self::RULES.iter().map(|rule| rule.name);
        let names = numbers.chain(Self::WORDS.iter().map(|word| word.name));
        names
            .filter_map(|name| Some((name, self.get(name)?)))
            .collect()
    }
}

/// All sets together.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UsualValues {
    pub canopy: CanopyRules,
    pub timberwall: TimberwallRules,
    pub walls: UsualWalls,
    pub floors: UsualFloors,
    pub roofs: UsualRoofs,
    pub elements: UsualElements,
    pub materials: UsualMaterials,
    pub tenons: UsualTenons,
    pub braces: UsualBraces,
    pub stairs: UsualStairs,
    pub railings: UsualRailings,
    pub fasteners: UsualFasteners,
    pub panels: UsualPanels,
}

impl Session {
    pub fn usual<T: Usual>(&self) -> &T {
        T::of(&self.usual)
    }

    /// Changes what new constructions of this kind are made of; refused if a value is out of its limits. What is there
    /// stays as it is.
    pub fn set_usual<T: Usual>(&mut self, own: T) -> Result<(), Message> {
        own.check()?;
        *T::of_mut(&mut self.usual) = own;
        Ok(())
    }
}
