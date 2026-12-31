//! Sets of plans: which plans are printed together and in which order. The numbers of the sheets come from their places
//! in the set when they are drawn, so that a new sheet makes none of the others out of date.

mod commands;
mod now;
mod of_parts;
mod of_permit;

use std::collections::BTreeMap;

use frato_drawing::PlanInput;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::stored::{Drawing, LAST, MOST_DRAWINGS, one_line, prefix, request_in, source_of};
use super::storey::renamed;
use crate::doc::Doc;
use crate::permit::{Asked, Compass, PermitAsk, is_name_of_all, name_of_sheet, walls_of};
use crate::plan_sheets::{Request, Scope};

pub(super) use commands::named_first;
pub(super) use now::{Says, SetsNow, said_asleep};
pub(super) use of_parts::undrawn_parts;
pub(super) use of_permit::is_of_permit;

/// Plans that belong together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct PlanSet {
    /// No plan and no other set has this number.
    pub id: u64,
    pub name: String,
    /// In the order in which they are printed. A plan is in one set at most.
    #[serde(default)]
    pub plans: Vec<u64>,
    /// What the plans of a permit in it were asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permit: Option<Asked>,
    /// What plans of the permit show that somebody took out or threw away. They are not missing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub without: Vec<Value>,
    #[serde(flatten)]
    pub rest: BTreeMap<String, Value>,
}

/// Whether both ask a permit for the same plan.
fn is_same(one: &Request, kind: crate::permit::Kind, scope: &Scope) -> bool {
    let own = one.permit.map(|ask| ask.kind());
    own.is_some_and(|own| own.is_same(kind)) && (!kind.is_ground() || one.scope == *scope)
}

impl PlanSet {
    /// The set as far as it makes sense, and how much of it does not. `takes` says whether it can have a plan.
    pub(super) fn from_file(
        value: &Value,
        mut takes: impl FnMut(u64) -> bool,
    ) -> Option<(Self, usize)> {
        let all = value.as_object()?;
        let is_whole = |key: &str| !matches!(key, "plans" | "permit" | "without");
        let map = all.iter().filter(|(key, _)| is_whole(key));
        let map = map.map(|(key, own)| (key.clone(), own.clone()));
        let mut own: Self = serde_json::from_value(Value::Object(map.collect())).ok()?;
        if !(1..=LAST).contains(&own.id) {
            return None;
        }
        own.name = one_line(&own.name);
        let mut lost = 0;
        for plan in all.get("plans").and_then(Value::as_array)? {
            match plan.as_u64().filter(|plan| takes(*plan)) {
                Some(plan) => own.plans.push(plan),
                None => lost += 1,
            }
        }
        if let Some(asked) = all.get("permit").filter(|own| !own.is_null()) {
            own.permit = Asked::deserialize(asked).ok().filter(Asked::is_sound);
            lost += usize::from(own.permit.is_none());
        }
        for recipe in all
            .get("without")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if request_in(recipe).is_some() && own.without.len() < MOST_DRAWINGS {
                own.without.push(recipe.clone());
            } else {
                lost += 1;
            }
        }
        Some((own, lost))
    }

    /// Whether somebody who writes this name means it.
    fn is_called(&self, name: &str) -> bool {
        self.name.to_lowercase() == name.to_lowercase()
    }

    /// Takes a plan out. What it shows of the permit is not missing from then on.
    pub(super) fn let_go(&mut self, plan: &Drawing) {
        self.plans.retain(|own| *own != plan.id);
        if self.permit.is_none() {
            return;
        }
        for recipe in plan.recipes().map(|(_, recipe)| recipe) {
            let is_permit = request_in(recipe).is_some_and(|own| own.permit.is_some());
            if is_permit && self.without.len() < MOST_DRAWINGS && !self.without.contains(recipe) {
                self.without.push(recipe.clone());
            }
        }
    }

    /// Takes a plan in at the end. What it shows is wanted again.
    pub(super) fn take_in(&mut self, plan: &Drawing) {
        if !self.plans.contains(&plan.id) {
            self.plans.push(plan.id);
        }
        let shown: Vec<Request> = plan.permits().map(|(_, request)| request).collect();
        self.without.retain(|recipe| {
            let own = request_in(recipe).and_then(|own| Some((own.permit?.kind(), own.scope)));
            !own.is_some_and(|(kind, scope)| shown.iter().any(|one| is_same(one, kind, &scope)))
        });
    }

    fn is_without(&self, kind: crate::permit::Kind, scope: &Scope) -> bool {
        let mut own = self.without.iter().filter_map(request_in);
        own.any(|own| is_same(&own, kind, scope))
    }
}

impl Drawing {
    /// Whether it is about plans of a building permit: then its title block is that of a permit.
    pub fn is_permit(&self) -> bool {
        self.recipe.get("permit").is_some_and(|own| !own.is_null())
    }

    /// The plans of a permit on it, by the numbers of their sources.
    pub fn permits(&self) -> impl Iterator<Item = (u64, Request)> {
        let all = self.recipes();
        let all = all.filter_map(|(source, recipe)| Some((source, request_in(recipe)?)));
        all.filter(|(_, request)| request.permit.is_some())
    }

    /// What its title block calls it.
    pub fn title(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.name)
    }

    /// What a print of the sheet of a permit is compared by besides the parts: what it is called, and the number that
    /// somebody gave it. Its place in the set is not part of it.
    pub fn head_state(&self) -> Option<PlanInput> {
        self.is_permit().then(|| PlanInput {
            name: self.title().to_owned(),
            number: self.number.clone().unwrap_or_default(),
            ..PlanInput::default()
        })
    }

    /// The sheet of a permit with the names that it has now. None if they are the same.
    fn named_anew(
        &self,
        live: impl Fn(&PermitAsk, bool) -> Option<String>,
        is_there: impl Fn(&Scope) -> bool,
    ) -> Option<Self> {
        if !self.is_permit() {
            return None;
        }
        let mut next = self.clone();
        let mut names: Vec<(PermitAsk, String, bool)> = Vec::new();
        // A storey that is gone is not named, unless nothing else is on the sheet.
        let is_gone = |own: &Request| own.ground.is_some() && !is_there(&own.scope);
        let are_all_gone = self.permits().all(|(_, own)| is_gone(&own));
        for (source, request) in self.permits() {
            let Some(ask) = request.permit else { continue };
            let name = live(&ask, request.german).unwrap_or_else(|| request.name.clone());
            let is_plain = ask.is_elevation() || ask.kind().is_ground();
            let views = next.views.iter_mut();
            let views = views.filter(|view| source_of(&view.id).0 == source);
            for view in views.filter(|view| is_plain && view.show.name.is_none()) {
                if !view.name.is_empty() {
                    view.name = one_line(&name);
                }
            }
            if are_all_gone || !is_gone(&request) {
                names.push((ask, name, request.german));
            }
        }
        if let (Some(old), Some((ask, _, german))) = (&self.title, names.first()) {
            let own = names.iter().map(|(_, name, _)| name.clone());
            let own: Vec<String> = own.collect();
            let title = one_line(&name_of_sheet(ask, own, *german, is_name_of_all(old)));
            if title != *old {
                let both = (old.clone(), title.clone());
                if let Some(name) = renamed(&self.name, &both) {
                    next.name = name;
                }
                next.title = Some(title);
            }
        }
        (next != *self).then_some(next)
    }
}

impl Doc {
    /// Lets the sheets of parts be called after these, and those of a permit after the storeys and the points of the compass,
    /// as they are now.
    pub fn plans_follow_names(&mut self) {
        self.part_sheets_follow_names();
        if !self.drawings.iter().any(|own| own.is_permit()) {
            return;
        }
        let compass = Compass::of(self);
        let live = |ask: &PermitAsk, german| compass.as_ref()?.name(ask, german);
        let is_there = |scope: &Scope| match scope {
            Scope::Storey(name) => walls_of(self).iter().any(|own| own.storey == *name),
            scope => *scope != Scope::NO_LEVEL,
        };
        let named = self.drawings.iter();
        let named: Vec<Drawing> = named
            .filter_map(|own| own.named_anew(live, is_there))
            .collect();
        for own in named {
            self.drawings.put(std::sync::Arc::new(own));
        }
    }
}

/// The key of a view of the source with this number.
fn is_of(source: u64, view: &str) -> bool {
    source <= 1 && source_of(view).0 == 1 || source > 1 && view.starts_with(&prefix(source))
}
