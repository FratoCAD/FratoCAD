//! The sheet of one part as a plan that is kept: what it is drawn from, and with which parts it is shared. It belongs to
//! one element. The equal ones, their number and their quantity are those of the moment.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use frato_command::{CommandError, Message};
use frato_drawing::{Feature, PlanInput};
use frato_geom::Frame;
use frato_lists::{IdentitySettings, Twin, identical_twins};
use frato_timber::ElementId;

use super::{Group, together};
use crate::commands::{geometry_error, not_built, refused};
use crate::doc::{Doc, PRODUCTION};
use crate::engine::Plan;
use crate::permit::Shared;
use crate::session::Session;

/// The production parts as they share their sheets, in one state of the drawing.
pub(crate) struct Groups {
    groups: Vec<Group>,
    of: HashMap<ElementId, usize>,
    plan: Arc<Plan>,
}

impl Groups {
    pub(crate) fn of(&self, id: ElementId) -> Option<&Group> {
        self.groups.get(*self.of.get(&id)?)
    }
}

/// The parts that a sheet is for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Equals {
    /// Sorted, with the one that the sheet belongs to.
    pub ids: Vec<u64>,
    pub number: Option<u32>,
    /// Other parts carry this number too.
    pub is_mixed: bool,
}

/// What becomes of a sheet whose part is gone.
pub(crate) enum Heir {
    /// This one is equal and lies in its frame like the one that is gone.
    Goes(u64),
    /// This one is equal, but is turned round, so that its sides are others.
    IsTurned(u64),
}

/// Whether a part lies in its frame like another one of its equals.
fn lies_alike(a: &Frame, b: &Frame) -> bool {
    let ways = [(a.x(), b.x()), (a.y(), b.y()), (a.z(), b.z())];
    ways.iter().all(|(a, b)| (*a - *b).length() < 1e-3)
}

impl Session {
    pub(crate) fn groups_in<'a>(&self, shared: &'a Shared) -> Result<&'a Groups, CommandError> {
        if let Some(known) = shared.groups.get() {
            return Ok(known);
        }
        let (groups, _, plan) = self.sheet_groups()?;
        let ids = groups.iter().enumerate();
        let of = ids.flat_map(|(at, group)| group.ids.iter().map(move |id| (*id, at)));
        let of = of.collect();
        Ok(shared.groups.get_or_init(|| Groups { groups, of, plan }))
    }

    /// The parts that have one sheet with this one now. None if it has no sheet.
    pub(crate) fn equals_of(&self, id: u64, shared: &Shared) -> Option<Equals> {
        let group = self.groups_in(shared).ok()?.of(ElementId(id))?;
        Some(Equals {
            ids: group.ids.iter().map(|id| id.0).collect(),
            number: group.number,
            is_mixed: group.is_mixed,
        })
    }

    /// Every kind of equal parts that has a sheet, in the order of the numbers.
    pub(crate) fn kinds_of_parts(&self, shared: &Shared) -> Result<Vec<Equals>, CommandError> {
        let all = self.groups_in(shared)?.groups.iter();
        let all = all.map(|group| Equals {
            ids: group.ids.iter().map(|id| id.0).collect(),
            number: group.number,
            is_mixed: group.is_mixed,
        });
        Ok(all.collect())
    }

    /// The first element of each kind of equal parts among these.
    pub(crate) fn one_of_each(
        &self,
        ids: &BTreeSet<u64>,
        shared: &Shared,
    ) -> Result<(Vec<u64>, super::SheetRequest), CommandError> {
        let groups = &self.groups_in(shared)?.groups;
        let scope = ids.iter().copied().map(ElementId).collect();
        let (chosen, request) = self.select_sheets(groups, &scope)?;
        let first = chosen.iter().filter_map(|group| {
            let mut own = group.ids.iter().map(|id| id.0);
            own.find(|id| ids.is_empty() || ids.contains(id))
        });
        Ok((first.collect(), request))
    }

    /// The first element of each sheet that a part number has.
    pub(crate) fn sheets_of_number(
        &self,
        number: u32,
        shared: &Shared,
    ) -> Result<Vec<u64>, CommandError> {
        let groups = self.groups_in(shared)?.groups.iter();
        let own = groups.filter(|group| group.number == Some(number));
        Ok(own.map(|group| group.first().0).collect())
    }

    /// The state in which the sheets of a number would be printed now. None if one of its parts has no sheet.
    pub(crate) fn print_of_number(&self, number: u32, shared: &Shared) -> Option<String> {
        let all = self.groups_in(shared).ok()?;
        let own = all
            .groups
            .iter()
            .filter(|group| group.number == Some(number));
        let own = own.map(|group| self.sheet_row(&all.plan, group, group.first(), false));
        let own: Vec<String> = own
            .map(|row| row.ok().map(|row| row.fingerprint()))
            .collect::<Option<_>>()?;
        (!own.is_empty()).then(|| together(&own))
    }

    /// Why there is no sheet of this element now, if there is none.
    pub(crate) fn why_no_sheet(&self, id: u64, shared: &Shared) -> Option<CommandError> {
        self.group_of(ElementId(id), shared).err()
    }

    fn group_of<'a>(
        &self,
        id: ElementId,
        shared: &'a Shared,
    ) -> Result<(&'a Groups, &'a Group), CommandError> {
        let model = &self.history.state().model;
        if model.element(id).is_none() {
            return Err(refused(
                "The timber of this sheet is not in the drawing any more, and none that is equal to it. What was done by hand waits until it is back.",
                "Das Holz dieses Blatts ist nicht mehr in der Zeichnung und kein gleiches auch nicht. Was von Hand gemacht wurde, wartet, bis es wieder da ist.",
            ));
        }
        let all = self.groups_in(shared)?;
        let group = all.of(id).ok_or_else(|| {
            let name = model.called(id);
            refused(
                format!(
                    "{name} gets no sheet now: auxiliary elements and what is bought have none."
                ),
                format!(
                    "{name} bekommt jetzt kein Blatt: Hilfshölzer und Zugekauftes haben keines."
                ),
            )
        })?;
        Ok((all, group))
    }

    /// What the sheet of this element is drawn from.
    pub(crate) fn part_input(&self, id: u64, shared: &Shared) -> Result<PlanInput, CommandError> {
        let doc = self.history.state();
        let id = ElementId(id);
        let (all, group) = self.group_of(id, shared)?;
        let row = self.sheet_row(&all.plan, group, id, shared.with_mesh)?;
        let missing = || not_built(&doc.model, id);
        let element = doc.model.element(id).ok_or_else(missing)?;
        let planned = all.plan.part(id).ok_or_else(missing)?;
        let (mut part, _) = self
            .plan_part(planned, element, false)?
            .ok_or_else(missing)?;
        // The sheet begins with the finished wood, and so do its views.
        let start = -row.begins;
        let frame = element.frame.moved(-element.frame.x() * start);
        part.frame = frame.map_err(geometry_error)?;
        part.blank = row.blank.clone();
        // All of them, in the order of the part, so that each hole is known by its joint.
        let cuts = planned.part.cuts.iter().map(|own| &own.cut);
        part.features = Feature::from_cuts(&row.blank, start, cuts).map_err(geometry_error)?;
        part.mesh = Arc::new(row.mesh.clone());
        Ok(PlanInput::of_part(Arc::new(row), part))
    }

    /// Which of their equals the sheets of parts go over to that were there `before` and are gone now. The solids have to
    /// be those of `before` still.
    pub(crate) fn heirs(&self, before: &Doc, gone: &BTreeSet<u64>) -> BTreeMap<u64, Heir> {
        let found = || {
            let inputs = self.inputs_of(before, PRODUCTION).ok()?;
            let numbering = self.numbering_of(before, &inputs).ok()?;
            let twins = identical_twins(&inputs, &IdentitySettings::default()).ok()?;
            Some((numbering, twins))
        };
        let Some((numbering, twins)) = found() else {
            return BTreeMap::new();
        };
        let doc = self.history.state();
        let heir = |id: &u64| {
            let mut classes = numbering.classes.iter();
            let class = classes.find(|class| class.elements.contains(id))?;
            let all: &Vec<Twin> = twins
                .iter()
                .find(|all| all.iter().any(|own| own.id == *id))?;
            let old = all.iter().find(|own| own.id == *id)?;
            let left = all.iter().filter(|own| {
                own.id != *id && class.elements.contains(&own.id) && doc.contains(ElementId(own.id))
            });
            let first = left.min_by_key(|own| (!lies_alike(&own.frame, &old.frame), own.id))?;
            Some(if lies_alike(&first.frame, &old.frame) {
                Heir::Goes(first.id)
            } else {
                Heir::IsTurned(first.id)
            })
        };
        gone.iter()
            .filter_map(|id| Some((*id, heir(id)?)))
            .collect()
    }
}

/// What to say when a sheet goes on with another part, or could not.
pub(crate) fn said_heir(name: &str, called: &str, heir: &Heir) -> Message {
    match heir {
        Heir::Goes(_) => Message::new(
            format!(
                "The timber of the sheet “{name}” is gone. It goes on with {called}, which is equal."
            ),
            format!(
                "Das Holz des Blatts „{name}“ ist weg. Es gilt jetzt für {called}, das gleich ist."
            ),
        ),
        Heir::IsTurned(_) => Message::new(
            format!(
                "The timber of the sheet “{name}” is gone. {called} is equal but turned round, so its sides are others: the sheet waits, and drawplan parts= makes a new one for it."
            ),
            format!(
                "Das Holz des Blatts „{name}“ ist weg. {called} ist gleich, aber umgedreht, seine Seiten sind also andere: Das Blatt wartet, und „planzeichnen teile=“ legt ein neues dafür an."
            ),
        ),
    }
}
