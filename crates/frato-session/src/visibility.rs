//! Which elements are hidden. This belongs to the view, not to the drawing: it is not undone with the
//! model and does not count as an unsaved change. It has a short history of its own. Whenever the
//! drawing is saved, what is hidden at that moment goes into the file, and is hidden when it opens.
//!
//! Chosen parts can stay visible in a saved view they do not belong to. Those are guests: one sees them, but plans,
//! sheets and lists of what is visible go without them, and in the file they are hidden.

use std::collections::{BTreeSet, VecDeque};

use frato_timber::ElementId;

/// How many steps `edit.show` can go back.
const STEPS: usize = 10;

#[derive(Debug, Default, PartialEq)]
struct State {
    hidden: BTreeSet<ElementId>,
    /// Visible, but not of the view that is shown.
    guests: BTreeSet<ElementId>,
}

#[derive(Debug, Default)]
pub(crate) struct Visibility {
    now: State,
    back: VecDeque<State>,
    forward: Vec<State>,
}

impl Visibility {
    /// For a drawing that opens. There is nothing to go back to.
    pub fn new(hidden: BTreeSet<ElementId>) -> Self {
        let guests = BTreeSet::new();
        Self {
            now: State { hidden, guests },
            ..Self::default()
        }
    }

    pub fn hidden(&self) -> &BTreeSet<ElementId> {
        &self.now.hidden
    }

    pub fn guests(&self) -> &BTreeSet<ElementId> {
        &self.now.guests
    }

    pub fn is_hidden(&self, id: ElementId) -> bool {
        self.now.hidden.contains(&id)
    }

    /// Whether an element is visible and belongs to what is shown.
    pub fn belongs(&self, id: ElementId) -> bool {
        !self.is_hidden(id) && !self.now.guests.contains(&id)
    }

    /// What is hidden in the file.
    pub fn without_guests(&self) -> BTreeSet<ElementId> {
        self.now.hidden.union(&self.now.guests).copied().collect()
    }

    /// Of the guests only those stay guests that are named here.
    pub fn keep_guests(&mut self, is_guest: impl Fn(ElementId) -> bool) {
        self.now.guests.retain(|id| is_guest(*id));
    }

    /// Makes `hidden` the current state. Guests that are not hidden by it stay guests. An equal state is no step.
    pub fn set(&mut self, hidden: BTreeSet<ElementId>) {
        let guests = self.now.guests.difference(&hidden).copied().collect();
        self.set_with(hidden, guests);
    }

    /// Makes `hidden` with these guests the current state.
    pub fn set_with(&mut self, hidden: BTreeSet<ElementId>, guests: BTreeSet<ElementId>) {
        let new = State { hidden, guests };
        if self.now == new {
            return;
        }
        self.back.push_back(std::mem::replace(&mut self.now, new));
        if self.back.len() > STEPS {
            self.back.pop_front();
        }
        self.forward.clear();
    }

    /// False if there is no earlier state.
    pub fn go_back(&mut self) -> bool {
        let Some(state) = self.back.pop_back() else {
            return false;
        };
        self.forward.push(std::mem::replace(&mut self.now, state));
        true
    }

    /// False if there is no later state.
    pub fn go_forward(&mut self) -> bool {
        let Some(state) = self.forward.pop() else {
            return false;
        };
        self.back.push_back(std::mem::replace(&mut self.now, state));
        true
    }

    /// Forgets elements that are gone, so that an element that gets the same id later is visible.
    pub fn prune(&mut self, exists: impl Fn(ElementId) -> bool) {
        let states = self.back.iter_mut().chain(&mut self.forward);
        for state in states.chain([&mut self.now]) {
            state.hidden.retain(|id| exists(*id));
            state.guests.retain(|id| exists(*id));
        }
    }
}
