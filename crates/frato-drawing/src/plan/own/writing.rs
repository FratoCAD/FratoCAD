//! How a value is written: its unit, how far it is rounded, and the words beside it.

use serde::{Deserialize, Serialize};

use crate::figures::{Figures, metres};
use crate::sheet::Language;
use crate::words::number;

/// The unit a length is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    #[serde(rename = "mm")]
    Millimetres,
    #[serde(rename = "cm")]
    Centimetres,
    #[serde(rename = "m")]
    Metres,
}

/// How lengths are written where that is not as usual on the plan.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Writing {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<Unit>,
    /// Rounded to a multiple of this, in mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
}

impl Writing {
    /// This one, and where it says nothing, the other one.
    pub(crate) fn or(self, other: Self) -> Self {
        Self {
            unit: self.unit.or(other.unit),
            step: self.step.or(other.step),
        }
    }

    /// Whether so many equal lengths make up the whole one as they are written.
    pub(crate) fn adds_up(self, length: f64, count: usize, whole: f64) -> bool {
        #[expect(clippy::cast_precision_loss, reason = "far below 2^52")]
        let sum = self.rounded(length) * count as f64;
        self.step.is_none() || (sum - self.rounded(whole)).abs() < 0.05
    }

    fn rounded(self, value: f64) -> f64 {
        // Equal lengths differ by the rounding of their numbers, and are written the same also when they lie in the
        // middle between two.
        let value = (value * 1e4).round() / 1e4;
        let step = self.step.filter(|step| step.is_finite() && *step > 0.0);
        step.map_or(value, |step| (value / step).round() * step)
    }

    /// A length in mm with so many decimals of a millimetre at most.
    pub(crate) fn length(
        self,
        value: f64,
        places: usize,
        figures: Figures,
        language: Language,
    ) -> String {
        let value = self.rounded(value);
        match self.unit {
            None => figures.with_places(value, places, language),
            Some(Unit::Millimetres) => number(value, places, language),
            Some(Unit::Centimetres) => number(value / 10.0, places + 1, language),
            // Tenths of a millimetre are there only if somebody asks for them.
            Some(Unit::Metres) if self.step.is_some_and(|step| step < 1.0) => {
                number(value / 1000.0, 4, language)
            }
            Some(Unit::Metres) => metres(value, language),
        }
    }
}

/// How the value of one dimension is written.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ValueText {
    /// In front of the number, such as `ca.`, and behind it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub before: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub after: String,
    #[serde(flatten)]
    pub writing: Writing,
}

impl Unit {
    pub(crate) fn sign(self) -> &'static str {
        match self {
            Self::Millimetres => "mm",
            Self::Centimetres => "cm",
            Self::Metres => "m",
        }
    }
}

impl ValueText {
    /// A length in mm with its words, as every dimension writes it: as it says itself, or as the plan says, or as all on
    /// this plan are.
    pub fn length(
        &self,
        value: f64,
        plan: Writing,
        figures: Figures,
        language: Language,
    ) -> String {
        let usual = match figures {
            Figures::Millimetres => Some(Unit::Millimetres),
            Figures::Metres => None,
        };
        let writing = self.writing.or(plan);
        let value = writing.length(value, 1, figures, language);
        self.around(&self.told(value, plan.unit.or(usual)))
    }

    /// The number with its unit if it has another one than `usual`, that of the values around it. Without it 300 cm
    /// would be read as 300 mm.
    pub(crate) fn told(&self, value: String, usual: Option<Unit>) -> String {
        match self.writing.unit.filter(|own| Some(*own) != usual) {
            Some(own) => format!("{value} {}", own.sign()),
            None => value,
        }
    }

    /// The number between its words.
    pub(crate) fn around(&self, value: &str) -> String {
        let all = [self.before.trim(), value, self.after.trim()].into_iter();
        let all: Vec<&str> = all.filter(|text| !text.is_empty()).collect();
        all.join(" ")
    }
}
