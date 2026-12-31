//! One output, checked before it is committed. A place is a row, sheet or part in
//! this output only. Its zero-based shares distinguish equal contributors.

use std::collections::{BTreeMap, BTreeSet};

use crate::{CommandError, Message};

pub struct Coverage<K> {
    keys: Vec<K>,
}

pub enum Decision<R> {
    Written { place: usize, share: usize },
    Left(R),
}

impl<K: Copy + Ord> Coverage<K> {
    /// Freeze the request in order, then any additional members promised by this output.
    pub fn new(asked: impl IntoIterator<Item = K>, expanded: impl IntoIterator<Item = K>) -> Self {
        let mut seen = BTreeSet::new();
        let all = asked.into_iter().chain(expanded);
        let keys = all.filter(|k| seen.insert(*k)).collect();
        Self { keys }
    }

    /// Compare actual occurrences with the final destinations and their declared
    /// multiplicities. Even a matching total cannot hide A twice in place of A and B.
    pub fn finish<R>(
        self,
        counts: &[usize],
        placed: impl IntoIterator<Item = (K, usize, usize)>,
        left: impl IntoIterator<Item = (K, R)>,
    ) -> Result<Vec<(K, Decision<R>)>, CommandError> {
        let mismatch = || {
            CommandError::Refused(Message::new(
                "The parts in the output do not match the request. Nothing was written.",
                "Die Teile in der Ausgabe passen nicht zum Auftrag. Es wurde nichts geschrieben.",
            ))
        };
        let mut decisions = BTreeMap::new();
        let mut slots = BTreeSet::new();
        for (key, place, share) in placed {
            let written = Decision::Written { place, share };
            if counts.get(place).is_none_or(|count| share >= *count)
                || !slots.insert((place, share))
                || decisions.insert(key, written).is_some()
            {
                return Err(mismatch());
            }
        }
        let total = counts.iter().copied().try_fold(0usize, usize::checked_add);
        if counts.contains(&0) || total != Some(slots.len()) {
            return Err(mismatch());
        }
        for (key, reason) in left {
            if decisions.insert(key, Decision::Left(reason)).is_some() {
                return Err(mismatch());
            }
        }
        if decisions.len() != self.keys.len() {
            return Err(mismatch());
        }
        let decision = |key| Ok((key, decisions.remove(&key).ok_or_else(mismatch)?));
        self.keys.into_iter().map(decision).collect()
    }
}
