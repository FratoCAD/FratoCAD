//! What an order says of a window besides its size: the glass, its values and the colours, and the glazing bars as one
//! types them and as the list has them.

use frato_command::{CommandError, Language, Message, number};
use frato_window::{BarKind, BarLayout, Bars};
use serde::{Deserialize, Serialize};

use crate::params::{Args, bad};
use crate::roof_plan::is_word;
use crate::specs::t;

/// The least and the highest U-value that is taken, in W/(m²K).
const U_VALUES: (f64, f64) = (0.1, 10.0);

/// Texts and numbers for the joiner. Nothing is calculated from them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Order {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub glass: String,
    /// Of the glass and of the whole window, in W/(m²K).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ug: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uw: Option<f64>,
    /// Whether it has to be safety glass.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub safety: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub colour_outside: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub colour_inside: String,
}

impl Order {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// A file may hold anything.
    pub fn is_sound(&self) -> bool {
        let words = [&self.glass, &self.colour_outside, &self.colour_inside];
        let mut values = [self.ug, self.uw].into_iter().flatten();
        words.iter().all(|word| is_word(word)) && values.all(is_u_value)
    }

    /// What is given; the rest stays. An empty text and a U-value of 0 take a value away.
    pub fn set(&mut self, args: &Args) -> Result<(), CommandError> {
        for (name, slot) in [
            ("glass", &mut self.glass),
            ("colour_outside", &mut self.colour_outside),
            ("colour_inside", &mut self.colour_inside),
        ] {
            if let Some(word) = word(args, name)? {
                *slot = word;
            }
        }
        for (name, slot) in [("ug", &mut self.ug), ("uw", &mut self.uw)] {
            let Some(value) = args.number(name) else {
                continue;
            };
            if value != 0.0 && !is_u_value(value) {
                let (least, most) = U_VALUES;
                let german = number(least, 1, Language::German);
                return Err(bad(
                    name,
                    format!("must be from {least} to {most} W/(m²K), or 0 for none"),
                    format!("muss zwischen {german} und {most} W/(m²K) liegen, oder 0 für keinen"),
                ));
            }
            *slot = (value != 0.0).then_some(value);
        }
        if let Some(safety) = args.flag("safety") {
            self.safety = safety;
        }
        Ok(())
    }

    /// The glass with the hint that the joiner must not miss.
    pub fn glass(&self, language: Language) -> String {
        let safety = t("safety glass", "Sicherheitsglas").get(language);
        let is_said = self.glass.to_lowercase().contains(&safety.to_lowercase());
        match (self.glass.as_str(), self.safety && !is_said) {
            (glass, false) => glass.to_owned(),
            ("", true) => safety.to_owned(),
            (glass, true) => format!("{glass}, {safety}"),
        }
    }
}

/// What a new window gets unless something else is typed.
#[derive(Debug, Default)]
pub(crate) struct UsualWindow {
    pub glass: String,
    pub bars: Option<Bars>,
    /// The bars as one types them, also if no window can have so many.
    pub typed: Option<String>,
}

impl UsualWindow {
    /// From the settings. What nobody could type is left out.
    pub fn of(glass: &str, bars: &str) -> Self {
        let glass = glass.trim();
        let glass = if is_word(glass) { glass } else { "" };
        let layout = layout_of(bars).flatten();
        let is_fine = |layout: &BarLayout| layout.panes().iter().all(|n| *n <= Bars::MOST_PANES);
        Self {
            glass: glass.to_owned(),
            typed: layout.as_ref().map(typed),
            bars: layout.filter(is_fine).map(|layout| Bars {
                layout,
                width: Bars::USUAL_WIDTH,
                kind: BarKind::default(),
            }),
        }
    }
}

/// What is wrong with the glazing bars of the settings, if anything.
pub(crate) fn check_bars(text: &str) -> Result<(), Message> {
    let is_fine = |layout: &BarLayout| layout.panes().iter().all(|n| *n <= Bars::MOST_PANES);
    if layout_of(text).is_some_and(|layout| layout.as_ref().is_none_or(is_fine)) {
        return Ok(());
    }
    let most = Bars::MOST_PANES;
    Err(Message::new(
        format!(
            "Say the panes across and up, such as 2x3, up to {most} each, or the distances of the bars."
        ),
        format!(
            "Nenn die Felder nebeneinander und übereinander, etwa 2x3, je bis zu {most}, oder die Abstände der Sprossen."
        ),
    ))
}

fn is_u_value(value: f64) -> bool {
    (U_VALUES.0..=U_VALUES.1).contains(&value)
}

/// A word that goes into lists.
pub(crate) fn word(args: &Args, name: &str) -> Result<Option<String>, CommandError> {
    let word = args.text(name).map(str::trim);
    if word.is_none_or(is_word) {
        return Ok(word.map(str::to_owned));
    }
    Err(bad(
        name,
        "is too long or has more than one line",
        "Der Text ist zu lang oder hat mehrere Zeilen",
    ))
}

/// Puts the bars that are given into a pane; whatever is not given stays.
pub(crate) fn set_bars(bars: &mut Option<Bars>, args: &Args) -> Result<(), CommandError> {
    if let Some(text) = args.text("bars") {
        let layout = layout_of(text).ok_or_else(|| {
            bad(
                "bars",
                "must be panes across and up such as 2x3, places such as 300;600/400 or none",
                "Sprossen schreibt man als Felder nebeneinander und übereinander wie 2x3, als Stellen wie 300;600/400 oder als keine",
            )
        })?;
        *bars = layout.map(|layout| Bars {
            layout,
            width: bars.as_ref().map_or(Bars::USUAL_WIDTH, |bars| bars.width),
            kind: bars
                .as_ref()
                .map_or_else(BarKind::default, |bars| bars.kind),
        });
    }
    let (width, kind) = (args.number("bar_width"), args.choice("bar_kind"));
    let Some(bars) = bars else {
        let name = if width.is_some() {
            "bar_width"
        } else {
            "bar_kind"
        };
        // Whoever takes the bars away may leave the rest of the line as it was.
        return if args.given("bars") || width.is_none() && kind.is_none() {
            Ok(())
        } else {
            Err(bad(
                name,
                "there are no glazing bars; type bars=2x3 with it",
                "Es gibt hier keine Sprossen; dazu gehört zum Beispiel sprossen=2x3",
            ))
        };
    };
    if let Some(width) = width {
        bars.width = width;
    }
    if let Some(kind) = kind {
        bars.kind = match kind {
            "dividing" => BarKind::Dividing,
            _ => BarKind::Glued,
        };
    }
    Ok(())
}

/// The inner none is a pane without bars.
#[allow(clippy::option_option)]
fn layout_of(text: &str) -> Option<Option<BarLayout>> {
    let text = text.trim().to_lowercase();
    if matches!(text.as_str(), "" | "0" | "none" | "no" | "keine" | "ohne") {
        return Some(None);
    }
    if let Some((across, up)) = text.split_once(['x', '×']) {
        let count = |text: &str| text.trim().parse::<u8>().ok().filter(|count| *count > 0);
        let panes = [count(across)?, count(up)?];
        return Some((panes != [1, 1]).then_some(BarLayout::Panes(panes)));
    }
    let places = |text: &str| -> Option<Vec<f64>> {
        let places = text.split([';', ' ']).filter(|place| !place.is_empty());
        let mut places = places
            .map(|place| place.replace(',', ".").parse::<f64>().ok())
            .collect::<Option<Vec<f64>>>()?;
        places.sort_by(f64::total_cmp);
        places
            .iter()
            .all(|place| place.is_finite())
            .then_some(places)
    };
    let (upright, level) = text.split_once('/').unwrap_or((&text, ""));
    let (upright, level) = (places(upright)?, places(level)?);
    let is_empty = upright.is_empty() && level.is_empty();
    (!is_empty).then_some(Some(BarLayout::At { upright, level }))
}

/// As one types them.
pub(crate) fn typed(layout: &BarLayout) -> String {
    match layout {
        BarLayout::Panes([across, up]) => format!("{across}x{up}"),
        BarLayout::At { upright, level } => {
            let join = |places: &[f64]| {
                let places: Vec<String> = places.iter().map(f64::to_string).collect();
                places.join(";")
            };
            match level.as_slice() {
                [] => join(upright),
                level => format!("{}/{}", join(upright), join(level)),
            }
        }
    }
}

pub(crate) fn key_of(kind: BarKind) -> &'static str {
    match kind {
        BarKind::Glued => "glued",
        BarKind::Dividing => "dividing",
    }
}

/// The bars of one leaf in the words of the order.
pub(crate) fn said_bars(bars: &Bars, language: Language) -> String {
    let say = |value: f64| {
        let decimals = u8::from((value - value.round()).abs() >= 0.05);
        number(value, decimals.into(), language)
    };
    let kind = match bars.kind {
        BarKind::Glued => t("glued on", "aufgeklebt"),
        BarKind::Dividing => t("dividing the glass", "glasteilend"),
    };
    let (upright, level) = match &bars.layout {
        BarLayout::Panes([across, up]) => (
            usize::from(across.saturating_sub(1)),
            usize::from(up.saturating_sub(1)),
        ),
        BarLayout::At { upright, level } => (upright.len(), level.len()),
    };
    let panes = format!("{} × {}", upright + 1, level + 1);
    let counted = match language {
        Language::English => format!("{panes} panes per leaf ({upright} upright, {level} level)"),
        Language::German => {
            format!("{panes} Felder je Flügel ({upright} senkrecht, {level} waagerecht)")
        }
    };
    let mut parts = vec![counted];
    if let BarLayout::At { upright, level } = &bars.layout {
        for (places, word) in [
            (upright, t("from the left at", "von links bei")),
            (level, t("from below at", "von unten bei")),
        ] {
            if !places.is_empty() {
                let places: Vec<String> = places.iter().map(|place| say(*place)).collect();
                parts.push(format!("{} {}", word.get(language), places.join(" / ")));
            }
        }
    }
    parts.push(format!("{} mm", say(bars.width)));
    parts.push(kind.get(language).to_owned());
    parts.join(", ")
}
