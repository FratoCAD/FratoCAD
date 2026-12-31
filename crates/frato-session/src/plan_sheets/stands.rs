//! What a kept plan stands on. Its first picture settles whether it is the sheet of a wall, of a truss or of a house, and
//! which parts say how its views look at it. What is drawn later is on the plan too, but a loose timber beside a wall
//! does not turn the sheet of the wall into one of a house.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{CommandError, Message};
use frato_drawing::PlanInput;
use frato_timber::ElementId;
use serde::{Deserialize, Serialize};

use super::layout::SetKind;
use super::{Request, Scope};
use crate::elements::OnSlope;
use crate::named::Named;
use crate::permit::Shared;
use crate::session::Session;

/// Which part belongs to which wall, floor or roof, by the kind and the number of that.
type Owners = HashMap<ElementId, (&'static str, u32)>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Stands {
    pub(super) kind: SetKind,
    /// The walls, floors and roofs it was made of: their numbers, by their kind. A house needs none, its views look along
    /// the axes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pieces: BTreeMap<String, BTreeSet<u32>>,
    /// The parts that belong to none of them.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    parts: BTreeSet<u64>,
}

impl Stands {
    /// Those of `ids` that it stands on: all of them for a house.
    pub(super) fn among(&self, ids: &BTreeSet<ElementId>, owners: &Owners) -> BTreeSet<ElementId> {
        let holds = |id: &&ElementId| {
            let is_of_piece = owners.get(id).is_some_and(|(kind, number)| {
                let own = self.pieces.get(*kind);
                own.is_some_and(|own| own.contains(number))
            });
            self.kind == SetKind::House || is_of_piece || self.parts.contains(&id.0)
        };
        ids.iter().filter(holds).copied().collect()
    }
}

/// What to say when nothing of that is left.
pub(crate) fn said_gone() -> Message {
    Message::new(
        "The parts this plan was made for are gone, so its views were chosen anew from what is there now. arrangeplan keeps them like that.",
        "Die Teile, für die dieser Plan gemacht ist, sind nicht mehr da; seine Ansichten richten sich deshalb neu nach dem, was jetzt da ist. „plananordnen“ behält das so bei.",
    )
}

impl Request {
    /// Whether how the parts lie decides about its views.
    fn is_laid_out(&self) -> bool {
        let is_set = |view: &String| super::layout::single(view).is_none();
        let is_cut_along = |ask: &super::SectionAsk| ask.toward.is_none();
        self.ground.is_none()
            && self.look.is_none()
            && (self.views.iter().any(is_set) || self.section.as_ref().is_some_and(is_cut_along))
    }

    /// Says which walls, assemblies and the like it names by their numbers.
    pub(crate) fn say_numbers(&self, named: &mut Named) {
        match &self.scope {
            Scope::Construction(id) => named.construction(*id),
            Scope::Assembly(id) => named.assembly(*id),
            Scope::Element(key) => named.element(key),
            _ => {}
        }
        let pieces = self.stands.iter().flat_map(|own| &own.pieces);
        for (kind, numbers) in pieces {
            numbers.iter().for_each(|own| named.unit(kind, *own));
        }
    }
}

impl Session {
    /// What a plan is drawn from that shall be kept, with what is worth telling, and what it stands on from now on.
    pub(crate) fn input_to_keep(
        &self,
        request: &mut Request,
        shared: &Shared,
    ) -> Result<(PlanInput, Vec<Message>), CommandError> {
        request.stands = None;
        let (input, notes, kind) = self.plan_input(request, shared)?;
        request.stands = self.stands(request, kind);
        Ok((input, notes))
    }

    fn stands(&self, request: &Request, kind: SetKind) -> Option<Stands> {
        if !request.is_laid_out() {
            return None;
        }
        let mut own = Stands {
            kind,
            pieces: BTreeMap::new(),
            parts: BTreeSet::new(),
        };
        if kind != SetKind::House {
            let owners = self.history.state().constructions.units();
            for id in self.plan_scope(&request.scope) {
                match owners.get(&id) {
                    Some((kind, number)) => {
                        let pieces = own.pieces.entry((*kind).to_owned());
                        pieces.or_default().insert(*number)
                    }
                    None => own.parts.insert(id.0),
                };
            }
        }
        Some(own)
    }

    /// What a kept plan stands on from now on, if nothing is left of what it stood on so far.
    pub(crate) fn stands_anew(&self, request: &Request) -> Result<Option<Stands>, CommandError> {
        if !request.is_laid_out() {
            return Ok(None);
        }
        if let Some(stands) = &request.stands {
            let (ids, _) = self.wanted_parts(request, &self.laid_now());
            let owners = self.history.state().constructions.units();
            if !stands.among(&ids, &owners).is_empty() {
                return Ok(None);
            }
        }
        let (_, _, kind) = self.plan_input(request, &Shared::new(false))?;
        Ok(self.stands(request, kind))
    }

    /// How the element of a roof slopes that these parts are of.
    pub(super) fn slope_under(&self, parts: &BTreeSet<ElementId>) -> Option<OnSlope> {
        let mut pieces = self.pieces();
        let own = pieces.find(|(home, element)| {
            let mut own = element.parts.iter().filter_map(|key| home.part(key));
            own.any(|id| parts.contains(&id))
        });
        own.and_then(|(_, element)| element.slope)
    }

    /// The name of the wall or the element that is all there is, for a plan that shows everything.
    pub(super) fn name_of_all(&self, request: &Request) -> Option<String> {
        let all = self.plan_scope(&Scope::All);
        let own = Request {
            scope: Scope::Ids(all.into_iter().map(|id| id.0).collect()),
            ..request.clone()
        };
        let own = self.plan_of_the_whole(own, false);
        matches!(own.scope, Scope::Construction(_) | Scope::Element(_)).then_some(own.name)
    }
}
