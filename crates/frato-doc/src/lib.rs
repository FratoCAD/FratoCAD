//! Undo, redo and the saved marker for a document of any type.
//!
//! [`History`] keeps the current state and one immutable snapshot per undo step. A snapshot is an
//! [`Arc`], so unchanged states cost nothing to keep. The document type `T` is cloned once per
//! edit: callers keep big data (meshes, solids, long lists) behind `Arc` inside `T`, so that the
//! clone copies pointers and not the data.

use std::sync::Arc;

use frato_command::Message;

/// Number of undo steps kept when no other limit is set.
pub const DEFAULT_LIMIT: usize = 1000;

/// One snapshot with the name of the edit it belongs to.
#[derive(Debug, Clone)]
struct Step<T> {
    name: Message,
    /// Undo list: the state before the edit. Redo list: the state after it.
    state: Arc<T>,
    /// Identity of `state`, used by the saved marker.
    id: u64,
}

/// The current state with undo and redo.
#[derive(Debug, Clone)]
pub struct History<T> {
    current: Arc<T>,
    current_id: u64,
    undo: Vec<Step<T>>,
    redo: Vec<Step<T>>,
    limit: usize,
    revision: u64,
    next_id: u64,
    /// Identity of the saved state; `None` when there is none (or it was dropped).
    saved: Option<u64>,
    /// Merge key of the last edit while it may still absorb further edits.
    open_key: Option<String>,
}

impl<T: Clone + PartialEq> History<T> {
    /// A history whose state counts as saved (`modified()` is false), for a document just loaded.
    pub fn new(initial: T) -> Self {
        Self {
            current: Arc::new(initial),
            current_id: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            limit: DEFAULT_LIMIT,
            revision: 0,
            next_id: 1,
            saved: Some(0),
            open_key: None,
        }
    }

    /// A history for a new document that has never been saved (`modified()` is true).
    pub fn new_unsaved(initial: T) -> Self {
        let mut history = Self::new(initial);
        history.saved = None;
        history
    }

    /// Sets the maximum number of undo steps; the oldest steps are dropped. Zero disables undo.
    #[must_use]
    pub fn with_limit(mut self, limit: usize) -> Self {
        self.set_limit(limit);
        self
    }

    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
        self.trim();
    }

    pub fn limit(&self) -> usize {
        self.limit
    }

    /// The current state.
    pub fn state(&self) -> &T {
        &self.current
    }

    /// The current state as a shared snapshot, for views that outlive the next edit.
    pub fn snapshot(&self) -> Arc<T> {
        Arc::clone(&self.current)
    }

    /// Runs `change` on a copy of the state. On `Err` nothing changes. If the state is equal
    /// afterwards, no step is recorded. Any recorded edit ends a running merge.
    pub fn edit<R, E>(
        &mut self,
        name: impl Into<Message>,
        change: impl FnOnce(&mut T) -> Result<R, E>,
    ) -> Result<R, E> {
        self.apply(name.into(), None, change)
    }

    /// Like [`edit`](Self::edit), but consecutive edits with the same `key` (typing in the
    /// inspector) form one step, named after the first of them. The merge ends with any other
    /// edit, with undo or redo, or with [`end_merge`](Self::end_merge).
    pub fn edit_merging<R, E>(
        &mut self,
        name: impl Into<Message>,
        key: &str,
        change: impl FnOnce(&mut T) -> Result<R, E>,
    ) -> Result<R, E> {
        self.apply(name.into(), Some(key), change)
    }

    /// Ends a running merge: the next edit starts a new step.
    pub fn end_merge(&mut self) {
        self.open_key = None;
    }

    fn apply<R, E>(
        &mut self,
        name: Message,
        key: Option<&str>,
        change: impl FnOnce(&mut T) -> Result<R, E>,
    ) -> Result<R, E> {
        let mut copy = T::clone(&self.current);
        let result = change(&mut copy)?;
        if copy == *self.current {
            return Ok(result);
        }
        let merge = key.is_some() && self.open_key.as_deref() == key && !self.undo.is_empty();
        if !merge {
            self.undo.push(Step {
                name,
                state: Arc::clone(&self.current),
                id: self.current_id,
            });
        }
        self.redo.clear();
        self.current = Arc::new(copy);
        self.current_id = self.fresh_id();
        self.open_key = key.map(str::to_owned);
        self.revision += 1;
        self.trim();
        Ok(result)
    }

    fn fresh_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn trim(&mut self) {
        if self.undo.len() > self.limit {
            let excess = self.undo.len() - self.limit;
            self.undo.drain(..excess);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Name of the edit that `undo` would take back.
    pub fn undo_name(&self) -> Option<&Message> {
        self.undo.last().map(|step| &step.name)
    }

    /// Name of the edit that `redo` would apply again.
    pub fn redo_name(&self) -> Option<&Message> {
        self.redo.last().map(|step| &step.name)
    }

    /// Takes back the last step. Returns its name, or `None` if there is nothing to undo.
    pub fn undo(&mut self) -> Option<Message> {
        let step = self.undo.pop()?;
        self.redo.push(Step {
            name: step.name.clone(),
            state: Arc::clone(&self.current),
            id: self.current_id,
        });
        self.current = step.state;
        self.current_id = step.id;
        self.open_key = None;
        self.revision += 1;
        Some(step.name)
    }

    /// Applies the last undone step again. Returns its name, or `None` if there is none.
    pub fn redo(&mut self) -> Option<Message> {
        let step = self.redo.pop()?;
        self.undo.push(Step {
            name: step.name.clone(),
            state: Arc::clone(&self.current),
            id: self.current_id,
        });
        self.current = step.state;
        self.current_id = step.id;
        self.open_key = None;
        self.revision += 1;
        self.trim();
        Some(step.name)
    }

    /// The number of the current state. Every edit makes a state with a number of its own, and undo and redo bring the
    /// number back with the state. Another history begins anew.
    pub fn state_id(&self) -> u64 {
        self.current_id
    }

    /// Grows with every change of the state, undo and redo included. Never goes back.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Marks the current state as the saved one and ends a running merge, so that later typing
    /// does not change what was saved.
    pub fn mark_saved(&mut self) {
        self.saved = Some(self.current_id);
        self.open_key = None;
    }

    /// True if the current state differs from the saved one. Undoing back to the saved state makes
    /// it false again; if the saved state has been dropped (limit, or redo cleared), it stays true.
    pub fn modified(&self) -> bool {
        self.saved != Some(self.current_id)
    }

    /// Number of undo steps held.
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    /// Number of redo steps held.
    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }
}

#[cfg(test)]
mod tests;
