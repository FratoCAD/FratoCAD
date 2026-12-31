//! The chosen elements, and in which order they were chosen.

use std::collections::BTreeSet;
use std::ops::Deref;

use frato_timber::ElementId;

/// Reads as the set of its elements. What is chosen at once counts in the order of the drawing.
#[derive(Debug, Clone, Default)]
pub(crate) struct Selection {
    chosen: BTreeSet<ElementId>,
    order: Vec<ElementId>,
    /// What was chosen before that, in its order. None of it need be there any more.
    earlier: Vec<ElementId>,
}

impl Selection {
    /// Chooses `next`. What was chosen before keeps its place, the rest comes after it.
    pub fn change_to(&mut self, next: BTreeSet<ElementId>) {
        self.keep(&next);
        self.order.retain(|id| next.contains(id));
        let new = next.iter().filter(|id| !self.chosen.contains(id));
        self.order.extend(new);
        self.chosen = next;
    }

    /// Chooses `next` anew: nothing keeps a place from before.
    pub fn start_with(&mut self, next: BTreeSet<ElementId>) {
        self.keep(&next);
        self.order = next.iter().copied().collect();
        self.chosen = next;
    }

    pub fn retain(&mut self, stays: impl Fn(&ElementId) -> bool) {
        self.chosen.retain(&stays);
        self.order.retain(stays);
    }

    /// Remembers what is chosen now, unless `next` only adds to it: clicks one after the other make one choice.
    fn keep(&mut self, next: &BTreeSet<ElementId>) {
        if !self.chosen.is_subset(next) {
            self.earlier.clone_from(&self.order);
        }
    }

    /// What was chosen before, as far as it is still there.
    pub fn earlier(&self, is_there: impl Fn(&ElementId) -> bool) -> Vec<ElementId> {
        self.earlier.iter().copied().filter(is_there).collect()
    }

    /// Chooses these in this order. What was chosen until now is the earlier choice then, so twice leads back.
    pub fn go_back_to(&mut self, order: Vec<ElementId>) {
        self.chosen = order.iter().copied().collect();
        let now = std::mem::replace(&mut self.order, order);
        if !now.is_empty() {
            self.earlier = now;
        }
    }

    /// As they were chosen, one after the other.
    pub fn in_order(&self) -> Vec<ElementId> {
        self.order.clone()
    }
}

impl Deref for Selection {
    type Target = BTreeSet<ElementId>;

    fn deref(&self) -> &Self::Target {
        &self.chosen
    }
}
