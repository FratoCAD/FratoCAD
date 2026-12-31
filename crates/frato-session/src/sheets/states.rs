//! Which part numbers have a sheet, and whether it still fits.

use std::collections::BTreeMap;

use frato_command::CommandError;
use frato_timber::ElementId;

use super::Group;
use crate::plan_sheets::drawing_list::State;
use crate::session::Session;

/// The sheets of one part number, or of equal parts without one.
pub(crate) struct PartSheets {
    pub number: Option<u32>,
    /// Empty if the last sheet is of parts that get none any more.
    pub ids: Vec<ElementId>,
    pub state: State,
}

impl Session {
    /// The numbered parts in the order of their numbers, then the others.
    pub(crate) fn part_sheets(&self) -> Result<Vec<PartSheets>, CommandError> {
        let (groups, _, plan) = self.sheet_groups()?;
        let printed = &self.history.state().printed;
        let mut numbered: BTreeMap<u32, Vec<&Group>> =
            printed.keys().map(|number| (*number, Vec::new())).collect();
        let mut others = Vec::new();
        for group in &groups {
            match group.number {
                Some(number) => numbered.entry(number).or_default().push(group),
                None => others.push(PartSheets {
                    number: None,
                    ids: group.ids.clone(),
                    state: State::Missing,
                }),
            }
        }
        let numbered = numbered.into_iter().map(|(number, own)| {
            let state = match printed.get(&number) {
                None => State::Missing,
                Some(print) => self.matching_sheets(&plan, own.iter().copied(), print),
            };
            let ids = own.iter().flat_map(|group| &group.ids).copied();
            PartSheets {
                number: Some(number),
                ids: ids.collect(),
                state,
            }
        });
        Ok(numbered.chain(others).collect())
    }
}
