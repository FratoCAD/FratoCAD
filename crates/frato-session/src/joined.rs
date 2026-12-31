//! Joined parts ("verbundene Hölzer"): elements that are moved, copied, rotated and selected
//! together. This is no mechanism of its own: a joined group is an assembly with the flag `joined`,
//! so that one object serves both. `edit.join` makes one without a name, `edit.separate` takes it
//! apart again (or, if it has a name or a number, only lets go of the joining).
//!
//! The switch `edit.join_mode` belongs to the session, not to the file: while it is off, every
//! command works on the elements it is given and nothing else.

use std::collections::BTreeSet;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
};
use frato_timber::ElementId;
use serde_json::json;

use crate::commands::{nothing_selected, refused};
use crate::modules::Module;
use crate::params::{Args, need};
use crate::session::Session;
use crate::specs::{ELEMENTS, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "edit.join" => session.edit_join(args),
        "edit.separate" => session.edit_separate(args),
        "edit.join_mode" => session.edit_join_mode(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| match id {
        "edit.join" | "edit.separate" if selection && session.selection.is_empty() => {
            Err(nothing_selected())
        }
        "edit.join" => session.need_elements(),
        _ => Ok(()),
    },
};

/// The commands of [`FOLLOW`] that make other walls out of whole walls or turn them into plain parts. Their windows go
/// along, as they do by themselves with a wall that is moved.
const WITH_WINDOWS: [&str; 6] = [
    "modify.copy",
    "modify.mirror",
    "modify.divide",
    "modify.transfer",
    "clipboard.copy",
    "catalog.save",
];

/// The commands that work on whatever is joined to the elements they are given.
const FOLLOW: [&str; 8] = [
    "modify.move",
    "modify.copy",
    "modify.rotate",
    "modify.mirror",
    "modify.divide",
    "modify.transfer",
    "clipboard.copy",
    "catalog.save",
];

static SPECS: &[CommandSpec] = &[
    spec(
        "edit.join",
        t("join", "koppeln"),
        t("Join", "Koppeln"),
        t(
            "Joins the chosen elements: from now on they are moved, copied, rotated and selected together.",
            "Koppelt die gewählten Hölzer: Sie werden von nun an gemeinsam verschoben, kopiert, gedreht und gewählt.",
        ),
        CommandGroup::Edit,
        None,
        &[ELEMENTS],
    ),
    spec(
        "edit.separate",
        t("separate", "entkoppeln"),
        t("Separate", "Entkoppeln"),
        t(
            "Takes the joining of the chosen elements apart again.",
            "Hebt die Kopplung der gewählten Hölzer wieder auf.",
        ),
        CommandGroup::Edit,
        None,
        &[ELEMENTS],
    ),
    spec(
        "edit.join_mode",
        t("joinmode", "koppelmodus"),
        t("Joined parts as one", "Gekoppelte Hölzer als eines"),
        t(
            "Switches on or off that joined elements work as one. Off, a single member can be moved, copied or selected.",
            "Schaltet ein oder aus, dass gekoppelte Hölzer als eines gelten. Ausgeschaltet lässt sich ein einzelnes Holz verschieben, kopieren oder wählen.",
        ),
        CommandGroup::Edit,
        None,
        &[p(
            "on",
            "Joined parts as one",
            "Gekoppelte Hölzer als eines",
            ParamKind::Flag,
            Fallback::Flag(true),
        )],
    ),
];

impl Session {
    /// Whether joined elements work as one at the moment.
    pub fn join_mode(&self) -> bool {
        self.join_mode
    }

    /// The elements and, while the switch is on, everything joined to them.
    pub(crate) fn expand_joined(&self, ids: &BTreeSet<ElementId>) -> BTreeSet<ElementId> {
        if self.join_mode {
            self.history.state().assemblies.expand_joined(ids)
        } else {
            ids.clone()
        }
    }

    /// Lets the commands that move or copy work on the joined parts as a whole, and copies of walls have the windows.
    pub(crate) fn follow_joined(&self, command: &str, args: &mut Args) {
        if !FOLLOW.contains(&command) {
            return;
        }
        let Some(given) = args.elements("elements") else {
            return;
        };
        let given: BTreeSet<ElementId> = given.iter().copied().collect();
        let mut all = self.expand_joined(&given);
        if WITH_WINDOWS.contains(&command) {
            all = self.history.state().constructions.with_windows(&all);
        }
        if all.len() != given.len() {
            args.set_elements("elements", all.into_iter().collect());
        }
    }

    fn edit_join(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        if ids.len() < 2 {
            return Err(refused(
                "Joining needs two elements at least.",
                "Zum Koppeln braucht es mindestens zwei Hölzer.",
            ));
        }
        self.edit(
            Message::new("Join", "Koppeln"),
            None,
            move |doc, outcome| {
                let id = doc.assemblies.create(&ids, "", "", true)?;
                outcome.value = json!({ "assembly": id });
                Ok(())
            },
        )
    }

    fn edit_separate(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let groups: BTreeSet<u64> = {
            let assemblies = &self.history.state().assemblies;
            let (owner, parent) = assemblies.owners();
            ids.iter()
                .filter_map(|id| assemblies.top_joined(*id, &owner, &parent))
                .collect()
        };
        if groups.is_empty() {
            return Err(refused(
                "None of the elements is joined.",
                "Keines der Hölzer ist gekoppelt.",
            ));
        }
        self.edit(
            Message::new("Separate", "Entkoppeln"),
            None,
            move |doc, outcome| {
                for id in &groups {
                    let plain = doc.assemblies.get(*id).is_some_and(|a| a.is_plain());
                    if plain {
                        doc.assemblies.dissolve(*id)?;
                    } else if let Some(assembly) = doc.assemblies.get_mut(*id) {
                        assembly.joined = false;
                    }
                }
                outcome.value = json!({ "assemblies": groups });
                Ok(())
            },
        )
    }

    /// Not an edit of the document: the switch is a state of the session.
    fn edit_join_mode(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.join_mode = need(args.flag("on"), "on")?;
        Ok(Outcome {
            value: json!({ "on": self.join_mode }),
            ..Outcome::default()
        })
    }
}
