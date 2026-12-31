//! What found no room on a plan, and what helps against it.

use crate::sheet::{Language, NoRoom, Sheet};
use crate::words::Words;

/// So many are called by name on the sheet, the others are counted.
const MOST_NAMED: usize = 3;

/// What gives more room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Remedy {
    /// The scale is chosen by the paper.
    LargerSheet,
    /// The scale is said, so another paper leaves everything as it is.
    LargerScale,
    /// Neither can be chosen.
    Nothing,
}

/// The sentence below the views, if there is something to say.
pub(super) fn said(
    sheet: &Sheet,
    words: &Words,
    language: Language,
    remedy: Remedy,
) -> Option<String> {
    if sheet.omitted == 0 {
        return None;
    }
    let named = sheet.named_without_room(language);
    let what = if named.is_empty() {
        format!("{} {}", sheet.omitted, words.no_room)
    } else {
        format!("{}: {named}", words.without_room)
    };
    Some(match remedy {
        Remedy::LargerSheet => format!("{what} – {}", words.larger_sheet),
        Remedy::LargerScale => format!("{what} – {}", words.larger_scale),
        Remedy::Nothing => what,
    })
}

impl Sheet {
    /// The names of all that found no room.
    pub fn all_without_room(&self, language: Language) -> Vec<String> {
        let names = self.without_room.iter();
        names.map(|own| own.said(language)).collect()
    }

    /// What found no room, up to three by name and the others as a number: `M12×240, Nr. 4 und 2 weitere`.
    pub fn named_without_room(&self, language: Language) -> String {
        let words = Words::of(language);
        let named = self.without_room.iter().take(MOST_NAMED);
        let named: Vec<String> = named.map(|own| own.said(language)).collect();
        let rest = self.omitted.saturating_sub(named.len());
        let some = named.join(", ");
        if rest == 0 || named.is_empty() {
            return some;
        }
        format!("{some} {} {rest} {}", words.and, words.further)
    }
}

impl NoRoom {
    /// What it is, in a few words: `Nr. 4`, `Maß 270` or the text itself.
    pub fn said(&self, language: Language) -> String {
        let words = Words::of(language);
        match self {
            Self::Number(text) => format!("{} {text}", words.short_number),
            Self::Value(text) => format!("{} {text}", words.one_dimension),
            Self::Text(text) => text.clone(),
        }
    }
}
