//! What of equal parts is in the building already, beside those that are to be made.

use crate::words::Words;

/// Whether a part is to be made, was there before the alteration, or is bought in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PartState {
    #[default]
    New,
    Existing,
    Demolished,
    /// Nobody makes it, new or old: also an old window is none of the parts that the lists count.
    Bought,
}

/// How many equal parts stay, go or are bought in. Nobody makes any of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct OldParts {
    pub existing: u32,
    pub demolished: u32,
    pub bought: u32,
}

impl OldParts {
    /// Whether all parts are to be made.
    pub fn is_empty(self) -> bool {
        self == Self::default()
    }

    /// What stands as the quantity, and the line below it. Where nothing is to be made, the state is in its place.
    pub(crate) fn quantity(self, new: u32, words: &Words) -> (String, Option<String>) {
        let all = [
            (self.existing, words.existing),
            (self.demolished, words.demolished),
            (self.bought, words.bought),
        ];
        let mut old = all
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, state)| format!("{count} {state}"));
        let own = (new == 0).then(|| old.next()).flatten();
        let rest: Vec<String> = old.collect();
        let below = (!rest.is_empty()).then(|| format!("{} {}", words.also, rest.join(", ")));
        (own.unwrap_or_else(|| new.to_string()), below)
    }
}

/// Counts parts by their state: those to be made, and the others.
pub fn count_states(states: impl IntoIterator<Item = PartState>) -> (u32, OldParts) {
    let (mut new, mut old) = (0_u32, OldParts::default());
    for state in states {
        let count = match state {
            PartState::New => &mut new,
            PartState::Existing => &mut old.existing,
            PartState::Demolished => &mut old.demolished,
            PartState::Bought => &mut old.bought,
        };
        *count = count.saturating_add(1);
    }
    (new, old)
}

/// The state of a bolt or plate from the parts it joins. It is to be made as long as one of them is new.
pub fn joined_state(parts: impl IntoIterator<Item = PartState>) -> PartState {
    let mut joined = None;
    for state in parts {
        joined = match (joined, state) {
            (_, PartState::New) => return PartState::New,
            (Some(PartState::Demolished), _) => joined,
            _ => Some(state),
        };
    }
    joined.unwrap_or_default()
}
