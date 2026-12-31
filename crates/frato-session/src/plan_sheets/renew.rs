//! `sheet.renew`: the printed plans that are out of date once more, and only these; see
//! `docs/specs/plans.md`, "Printing anew".

use std::collections::BTreeSet;
use std::path::PathBuf;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, plural,
};
use frato_drawing::Language;
use serde::Deserialize;
use serde_json::json;

use super::{PrintedPlan, Request, Scope};
use crate::drawings::storeys_now;
use crate::modules::Module;
use crate::params::{Args, need};
use crate::permit::Shared;
use crate::session::Session;
use crate::sheets::{Format, ORIENTATION, PAPERS, Print};
use crate::specs::{p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "sheet.renew" => session.sheet_renew(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

static SPECS: &[CommandSpec] = &[spec(
    "sheet.renew",
    t("renewplans", "pläneerneuern"),
    t("Renew plans", "Pläne erneuern"),
    t(
        "Redraws out-of-date plans with the views of the last print. Print load sheets and building permits separately.",
        "Zeichnet veraltete Pläne mit den Ansichten des letzten Drucks neu. Ladeblätter und Bauanträge druckst du gesondert.",
    ),
    CommandGroup::List,
    None,
    &[
        p(
            "path",
            "File (.pdf, .svg or .dxf)",
            "Datei (.pdf, .svg oder .dxf)",
            ParamKind::Path,
            Fallback::Required,
        ),
        p(
            "paper",
            "Paper",
            "Papier",
            ParamKind::Choice(&PAPERS),
            Fallback::Optional,
        ),
        ORIENTATION,
    ],
)];

/// Most names that a remark lists.
const MOST_NAMED: usize = 20;

/// What is out of date among the printed plans.
#[derive(Debug, Default)]
struct Plans {
    stale: Vec<(String, Request)>,
    /// Their parts do not exist any more: the keys and the names.
    gone: BTreeSet<String>,
    names_gone: Vec<String>,
    /// The name of a plan that cannot be drawn, and why.
    failed: Vec<(String, Message)>,
    has_permit: bool,
}

impl Session {
    /// Called only when somebody wants the print back. A doubtful ordinal is
    /// worth trying first, but even a match there must be unique.
    pub(crate) fn resolve_ground_print(
        &self,
        print: &PrintedPlan,
        request: &mut Request,
    ) -> Result<(), Message> {
        if !print.is_ground() {
            return Ok(());
        }
        let doc = self.history.state();
        if !print.needs_storey() {
            if request.scope == Scope::NO_LEVEL && print.tied(doc) {
                return Err(unclear_storey());
            }
            return Ok(());
        }
        let shared = Shared::new(false);
        let mut all = storeys_now(doc);
        all.sort_by_key(|own| own.scope != request.scope);
        let mut found = None;
        for own in all {
            request.scope = own.scope.clone();
            let (input, ..) = self
                .plan_input(request, &shared)
                .map_err(|_| unclear_storey())?;
            if print
                .fingerprint
                .split(':')
                .next()
                .is_some_and(|raw| raw == input.fingerprint())
                && found.replace(own).is_some()
            {
                return Err(unclear_storey());
            }
        }
        let own = found.ok_or_else(unclear_storey)?;
        request.name = own.title(request.german);
        request.scope = own.scope;
        Ok(())
    }

    fn stale_plans(&self) -> Result<Plans, CommandError> {
        let mut plans = Plans::default();
        let shared = Shared::new(false);
        let mut renewing = BTreeSet::new();
        for (key, printed) in &self.history.state().printed_plans {
            // A newer version may know plans that this one does not.
            let Ok(mut request) = Request::deserialize(&printed.request) else {
                continue;
            };
            if let Err(why) = self.resolve_ground_print(printed, &mut request) {
                plans.failed.push((request.name, why));
                continue;
            }
            if printed.is_ground() && request.scope == Scope::NO_LEVEL {
                plans.gone.insert(key.clone());
                plans.names_gone.push(request.name);
                continue;
            }
            let unbound = printed.needs_storey();
            if unbound {
                plans.gone.insert(key.clone());
            }
            let is_right = !unbound
                && match self.print_matches(key, printed, &mut request, &shared) {
                    Ok(current) => current == super::drawing_list::State::Current,
                    Err(_) if request.permit.is_some() => false,
                    Err(CommandError::Refused(why)) => {
                        // Load sheets always have an empty part scope, even when the load still exists.
                        let gone = match request.load {
                            Some(ask) => ask.missing_from(&self.history.state().loads),
                            None => !request.live && self.plan_scope(&request.scope).is_empty(),
                        };
                        if gone {
                            plans.gone.insert(key.clone());
                            plans.names_gone.push(request.name);
                        } else {
                            plans.failed.push((request.name, why));
                        }
                        continue;
                    }
                    Err(other) => return Err(other),
                };
            if is_right {
                continue;
            }
            if request.load.is_some() {
                plans.failed.push((request.name, changed_load()));
            } else if request.permit.is_some() {
                plans.has_permit = true;
            } else if !printed.is_ground()
                || renewing.insert((request.german, request.scope.clone()))
            {
                plans.stale.push((key.clone(), request));
            }
        }
        Ok(plans)
    }

    fn sheet_renew(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let format = Format::of(&path)?;
        let plans = self.stale_plans()?;
        let mut notes: Vec<Message> = plans.failed.iter().map(not_drawn).collect();
        if plans.has_permit {
            notes.push(Message::new(
                "The plans of the building permit are out of date too. They belong together: print them again with `permit`.",
                "Auch die Pläne für den Bauantrag sind veraltet. Sie gehören zusammen: Drucke sie mit „bauantrag“ neu.",
            ));
        }
        let (gone, names_gone) = (plans.gone, plans.names_gone);
        if plans.stale.is_empty() && gone.is_empty() {
            // A refusal is one message: the first reason and all that it holds for.
            let same = plans.failed.first().map(|(_, first)| {
                let names = plans.failed.iter().filter(|(_, why)| why == first);
                let names = named(&names.map(|(name, _)| name.clone()).collect::<Vec<_>>());
                not_drawn(&(names, first.clone()))
            });
            let why = same.or_else(|| notes.into_iter().next());
            return Err(CommandError::Refused(why.unwrap_or_else(|| {
                Message::new(
                    "No printed plan is out of date.",
                    "Kein gedruckter Plan ist veraltet.",
                )
            })));
        }
        if !names_gone.is_empty() {
            notes.push(gone_note(&names_gone));
        }
        let mut outcome = if let Some((_, first)) = plans.stale.first() {
            // One file has one language.
            let language = if first.german {
                Language::German
            } else {
                Language::English
            };
            let print = Print::of(args, language);
            self.print_and_forget(plans.stale, &path, format, print, gone)?
        } else {
            let label = Message::new("Forget plans", "Pläne vergessen");
            self.edit(label, None, move |doc, outcome| {
                doc.printed_plans.retain(|key, _| !gone.contains(key));
                outcome.value = json!({"files": [], "plans": []});
                Ok(())
            })?
        };
        if let Some(value) = outcome.value.as_object_mut() {
            value.insert("gone".to_owned(), json!(names_gone));
        }
        outcome.notes.extend(notes);
        Ok(outcome)
    }
}

fn changed_load() -> Message {
    Message::new(
        "The sheet has changed. Another load may now have this number. Check the load plan, choose the load and print it again with `loadsheets`.",
        "Das Blatt hat sich geändert. Die Nummer kann jetzt zu einer anderen Ladung gehören. Verladeplan prüfen, Ladung wählen und mit „ladeblätter“ neu drucken.",
    )
}

fn unclear_storey() -> Message {
    Message::new(
        "The storey of this print is unclear. Check the storeys and print the ground plans again with `groundplan`.",
        "Das Geschoss dieses Drucks ist unklar. Geschosse prüfen und die Grundrisse mit „grundriss“ neu drucken.",
    )
}

fn not_drawn((name, why): &(String, Message)) -> Message {
    Message::new(
        format!("The print of {name} was not renewed: {}", why.en),
        format!("Nicht erneuert wurde {name}: {}", why.de),
    )
}

fn named(names: &[String]) -> String {
    let mut list = names.iter().take(MOST_NAMED).cloned().collect::<Vec<_>>();
    if names.len() > MOST_NAMED {
        list.push("…".to_owned());
    }
    list.join(", ")
}

fn gone_note(names: &[String]) -> Message {
    let count = names.len();
    let list = named(names);
    Message::new(
        format!(
            "The parts or load numbers of {count} printed {} no longer exist: {list}. The print is forgotten.",
            plural(count, "plan", "plans")
        ),
        format!(
            "Zu {count} {} gibt es die Teile oder Ladungsnummern nicht mehr: {list}. Der Druck ist vergessen.",
            plural(count, "gedruckten Plan", "gedruckten Plänen")
        ),
    )
}
