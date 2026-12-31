//! Groups on a plan, and copies of what somebody put there. What is copied stays within the program: the clipboard of
//! the computer is neither read nor changed.

use std::collections::BTreeMap;

use egui::{Context, Event, Key, Ui};
use frato_command::{DrawnSheet, DrawnThing, Message, Text};
use serde_json::{Value, json};

use super::dimension_values::buttons;
use super::hit;
use super::{Act, Around, Board, CHOOSE_FIRST};
use crate::prompt::Request;

const GROUP: Text = Text::new("Group", "Gruppieren");
const APART: Text = Text::new("Take the group apart", "Gruppe auflösen");
const FRONT: Text = Text::new("To the front", "Nach vorn");
const BACK: Text = Text::new("To the back", "Nach hinten");
const COPY: Text = Text::new("Copy (Ctrl+C)", "Kopieren (Strg+C)");
const PASTE: Text = Text::new("Put the copy here (Ctrl+V)", "Kopie einsetzen (Strg+V)");
const KEEP: Text = Text::new("Keep as a symbol …", "Als Symbol merken …");
const NO_COPY: Text = Text::new(
    "Only what was put on the plan by hand can be copied.",
    "Kopieren lässt sich nur, was von Hand auf den Plan gesetzt ist.",
);
/// So far a copy stands beside the one before, in millimetres of the paper.
const BESIDE: f64 = 5.0;
/// So long after Ctrl a V that is let go still belongs to it, in seconds.
const LET_GO: f64 = 0.7;

/// What somebody copied from a plan.
#[derive(Debug, Clone, Default)]
pub(super) struct Copied {
    from: u64,
    keys: Vec<String>,
    /// How often it was put onto each plan.
    pasted: BTreeMap<u64, u32>,
}

/// What a click at a thing means, together with what else is chosen by it.
pub(super) fn with_group(sheet: &DrawnSheet, hit: usize) -> Option<Vec<String>> {
    let mut around = hit::outwards(&sheet.things, hit);
    let group = around.find_map(|at| sheet.things.get(at)?.group)?;
    Some(keys_of(&sheet.things, group))
}

fn keys_of(things: &[DrawnThing], group: u64) -> Vec<String> {
    let members = things.iter().filter(|thing| thing.group == Some(group));
    members.map(|thing| thing.key.clone()).collect()
}

impl Board {
    /// Of a frame that was pulled: a group is chosen as a whole.
    pub(super) fn whole_groups(sheet: &DrawnSheet, chosen: &mut Vec<String>) {
        let is_chosen = |thing: &&DrawnThing| chosen.contains(&thing.key);
        let groups = sheet.things.iter().filter(is_chosen);
        let mut groups: Vec<u64> = groups.filter_map(|thing| thing.group).collect();
        groups.sort_unstable();
        groups.dedup();
        for key in groups
            .into_iter()
            .flat_map(|group| keys_of(&sheet.things, group))
        {
            if !chosen.contains(&key) {
                chosen.push(key);
            }
        }
    }

    /// Keeps what is chosen for the next Ctrl+V.
    pub fn copy(&mut self) -> Act {
        let Some(from) = self.open.filter(|_| !self.chosen.is_empty()) else {
            return Act::Say(CHOOSE_FIRST.into());
        };
        let mut keys = self.meant();
        keys.retain(|key| Self::is_own(key));
        if keys.is_empty() {
            return Act::Say(NO_COPY.into());
        }
        let count = keys.len();
        self.copied = Some(Copied {
            from,
            keys,
            pasted: BTreeMap::new(),
        });
        Act::Say(if count == 1 {
            Message::new(
                "Copied. Ctrl+V puts it onto this plan or another one.",
                "Kopiert. Strg+V setzt es auf diesen oder einen anderen Plan.",
            )
        } else {
            Message::new(
                format!("{count} things copied. Ctrl+V puts them onto this plan or another one."),
                format!(
                    "{count} Dinge kopiert. Strg+V setzt sie auf diesen oder einen anderen Plan."
                ),
            )
        })
    }

    /// Puts a copy onto the open plan: on another one at the same place, else beside what is there.
    pub fn paste(&mut self) -> Option<Act> {
        let open = self.open?;
        let copied = self.copied.as_mut()?;
        let count = copied.pasted.entry(open).or_default();
        let steps = if copied.from == open {
            *count + 1
        } else {
            *count
        };
        *count += 1;
        let mut params = json!({ "drawing": copied.from, "things": copied.keys });
        if let Some(params) = params.as_object_mut() {
            if copied.from != open {
                params.insert("to".to_owned(), json!(open));
            }
            if steps > 0 {
                let way = BESIDE * f64::from(steps);
                params.insert("right".to_owned(), json!(way));
                params.insert("up".to_owned(), json!(-way));
            }
        }
        let id = "drawing.copy_things";
        Some(Act::Run(Request { id, params }))
    }

    /// Ctrl+C and Ctrl+V while a plan is open and nobody writes. egui says Ctrl+V only if the computer's clipboard has
    /// something, so the key that is let go counts as well.
    pub fn copy_keys(&mut self, ctx: &Context) -> Vec<Act> {
        let (mut copies, mut pastes) = (false, false);
        let has_copy = self.copied.is_some();
        ctx.input_mut(|input| {
            input.events.retain(|event| match event {
                Event::Copy => {
                    copies = true;
                    false
                }
                Event::Paste(_) | Event::PasteImage(_) if has_copy => {
                    pastes = true;
                    false
                }
                _ => true,
            });
            if pastes {
                self.is_pasted = true;
            }
            let (time, mut is_held) = (input.time, input.modifiers.command_only());
            for event in &input.events {
                let Event::Key {
                    key: Key::V,
                    pressed,
                    modifiers,
                    ..
                } = event
                else {
                    continue;
                };
                is_held |= modifiers.command_only();
                // As a letter it is told when it goes down, and as a part of Ctrl+V only when it is let go.
                if *pressed {
                    self.held.1 = true;
                    continue;
                }
                let is_letter = std::mem::take(&mut self.held.1);
                let is_done = std::mem::take(&mut self.is_pasted);
                // Many let go of Ctrl first.
                let is_meant = is_held || time - self.held.0 < LET_GO;
                pastes |= is_meant && !is_letter && !is_done;
            }
            if is_held {
                self.held.0 = time;
            }
        });
        let mut acts = Vec::new();
        if copies {
            acts.push(self.copy());
        }
        if pastes {
            acts.extend(self.paste());
        }
        acts
    }

    /// What can be done with things that somebody put on the plan, whatever they are.
    pub(super) fn about_groups(&mut self, ui: &mut Ui, around: Around<'_>, acts: &mut Vec<Act>) {
        let keys = self.meant();
        let groups: Vec<Option<u64>> = {
            let own = self.things().iter().filter(|own| keys.contains(&own.key));
            own.map(|own| own.group).collect()
        };
        let is_grouped = groups.iter().any(Option::is_some);
        let is_one = is_grouped
            && groups
                .windows(2)
                .all(|both| matches!(both, [a, b] if a == b));
        let run = |id: &'static str, more: (&str, Value)| {
            let mut params = json!({ "drawing": self.open, "things": keys });
            if let (Some(params), (name, value)) = (params.as_object_mut(), more) {
                params.insert(name.to_owned(), value);
            }
            Act::Run(Request { id, params })
        };
        let mut ways: Vec<(Text, Act)> = Vec::new();
        if keys.len() > 1 && !is_one {
            ways.push((GROUP, run("drawing.group", ("apart", json!(false)))));
        }
        if is_grouped {
            ways.push((APART, run("drawing.group", ("apart", json!(true)))));
        }
        ways.push((FRONT, run("drawing.order", ("to", json!("front")))));
        ways.push((BACK, run("drawing.order", ("to", json!("back")))));
        ways.push((KEEP, Act::Begin("drawing.symbol_save")));
        let mut labels: Vec<Text> = ways.iter().map(|(label, _)| *label).collect();
        labels.push(COPY);
        if let Some(clicked) = buttons(ui, &labels, around) {
            let act = ways.into_iter().nth(clicked).map(|(_, act)| act);
            acts.push(act.unwrap_or_else(|| self.copy()));
        }
    }

    /// The button for a copy that waits.
    pub(super) fn about_copy(&mut self, ui: &mut Ui, around: Around<'_>, acts: &mut Vec<Act>) {
        if self.copied.is_some() && buttons(ui, &[PASTE], around).is_some() {
            acts.extend(self.paste());
        }
    }
}
