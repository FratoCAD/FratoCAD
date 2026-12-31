//! Oversize and rounding: from the finished size to the size that is ordered.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{ListError, Result};
use crate::part::{PartInput, Section};

/// Oversize and rounding step of one direction, in millimetres. A step of 0 does not round.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Direction {
    pub oversize: f64,
    pub step: f64,
}

impl Direction {
    pub const fn new(oversize: f64, step: f64) -> Self {
        Self { oversize, step }
    }

    /// `value + oversize`, rounded up to a multiple of the step. A result that exceeds a multiple
    /// by less than a millionth of a millimetre does not tip over.
    pub fn apply(&self, value: f64) -> f64 {
        round_up(value + self.oversize, self.step)
    }

    fn check(&self) -> bool {
        self.oversize.is_finite()
            && self.oversize >= 0.0
            && self.step.is_finite()
            && self.step >= 0.0
    }
}

/// Rounds up to a multiple of `step`; `step <= 0` leaves the value alone.
pub fn round_up(value: f64, step: f64) -> f64 {
    if step > 0.0 && value.is_finite() {
        ((value - 1e-6) / step).ceil() * step
    } else {
        value
    }
}

/// The rounding of a solid, in millimetres; less than this is no wood.
const ROUNDING: f64 = 1e-3;

/// A length as it is written with so many decimals of a unit, `factor` of which are a millimetre: never shorter than the
/// timber, because somebody buys or saws by it.
pub fn written(length: f64, factor: f64, decimals: u8) -> f64 {
    let digits = 10_f64.powi(i32::from(decimals));
    let least = length - ROUNDING.min(length / 2.0);
    let value = (least * factor * digits).ceil() / digits;
    if value.is_finite() {
        value
    } else {
        length * factor
    }
}

/// What a rule applies to; an empty field matches everything.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RuleMatch {
    pub material: Option<String>,
    /// A name pattern; `*` stands for any text.
    pub name: Option<String>,
    /// Section size as the list shows it (width and height; a round member has its diameter as
    /// width).
    pub width: Option<f64>,
    pub height: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OversizeRule {
    pub matches: RuleMatch,
    pub length: Direction,
    pub width: Direction,
    pub height: Direction,
}

/// The sizes to order for one part. `width` and `height` follow the list: a panel has its width
/// and its thickness, a round member only the diameter as width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderSize {
    pub length: f64,
    pub width: Option<f64>,
    pub height: Option<f64>,
    /// Index of the rule that matched, if any.
    pub rule: Option<usize>,
}

/// An ordered list of rules; the first that matches wins. A rule given for one part by its id
/// comes before all of them; its `matches` are not looked at.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OversizeRules {
    pub rules: Vec<OversizeRule>,
    /// Rules of single parts, by the id of the part.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<u64, OversizeRule>,
}

const MAX_RULES: usize = 1000;
const MAX_PART_RULES: usize = 200_000;

impl OrderSize {
    /// With the smaller side of a rectangular timber as its width: lying and standing it is the same one to
    /// buy and to saw.
    pub(crate) fn on_its_side(self, section: Section) -> Self {
        match (section, self.width, self.height) {
            (Section::Rect { .. }, Some(width), Some(height)) => Self {
                width: Some(width.min(height)),
                height: Some(width.max(height)),
                ..self
            },
            _ => self,
        }
    }
}

impl OversizeRules {
    pub fn new(rules: Vec<OversizeRule>) -> Self {
        Self {
            rules,
            parts: BTreeMap::new(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.rules.len() > MAX_RULES || self.parts.len() > MAX_PART_RULES {
            return Err(ListError::TooLarge("oversize rules"));
        }
        let fine = (self.rules.iter().chain(self.parts.values()))
            .all(|r| r.length.check() && r.width.check() && r.height.check());
        if fine {
            Ok(())
        } else {
            Err(ListError::BadSetting("oversize or rounding step"))
        }
    }

    fn find(&self, part: &PartInput, section: Section) -> Option<usize> {
        let (w, h) = list_dims(section);
        self.rules.iter().position(|rule| {
            let m = &rule.matches;
            m.material
                .as_deref()
                .is_none_or(|x| x.trim().eq_ignore_ascii_case(part.material.trim()))
                && m.name.as_deref().is_none_or(|p| glob(p, &part.name))
                && m.width
                    .is_none_or(|x| w.is_some_and(|w| (w - x).abs() < 0.01))
                && m.height
                    .is_none_or(|x| h.is_some_and(|h| (h - x).abs() < 0.01))
        })
    }

    pub fn order_size(&self, part: &PartInput) -> OrderSize {
        self.order_size_from(part, part.section)
    }

    /// The same if the part is sawn from this section, as a board is from a wider one.
    pub(crate) fn order_size_from(&self, part: &PartInput, section: Section) -> OrderSize {
        let (w, h) = list_dims(section);
        let own = self.parts.get(&part.id);
        let index = if own.is_some() {
            None
        } else {
            self.find(part, section)
        };
        let Some(rule) = own.or_else(|| index.and_then(|i| self.rules.get(i))) else {
            return OrderSize {
                length: part.length,
                width: w,
                height: h,
                rule: None,
            };
        };
        OrderSize {
            length: rule.length.apply(part.length),
            width: w.map(|v| rule.width.apply(v)),
            height: h.map(|v| rule.height.apply(v)),
            rule: index,
        }
    }
}

/// Width and height as the list shows them.
pub(crate) fn list_dims(section: Section) -> (Option<f64>, Option<f64>) {
    match section {
        Section::Rect { width, height } => (Some(width), Some(height)),
        Section::Round { diameter } => (Some(diameter), None),
        Section::Panel { thickness, width } => (Some(width), Some(thickness)),
    }
}

/// Case-insensitive match with `*` for any text; spaces at the ends do not count.
pub fn glob(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.trim().to_lowercase().chars().collect();
    let text: Vec<char> = text.trim().to_lowercase().chars().collect();
    let (mut p, mut t) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, t));
                p += 1;
            }
            Some(c) if text.get(t) == Some(c) => {
                p += 1;
                t += 1;
            }
            _ => match star {
                Some((sp, st)) => {
                    p = sp + 1;
                    t = st + 1;
                    star = Some((sp, st + 1));
                }
                None => return false,
            },
        }
    }
    pattern
        .get(p..)
        .is_some_and(|rest| rest.iter().all(|c| *c == '*'))
}
