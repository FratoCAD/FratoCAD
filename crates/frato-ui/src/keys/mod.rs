//! Which key does what: the set somebody chose with their own changes, resolved against the commands
//! that there are. The rules stand in `docs/specs/keys.md`.

mod chord;
mod sets;
mod strokes;

use std::collections::BTreeMap;

use frato_command::{CommandGroup, CommandSpec, Language, ParamKind};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

pub(crate) use chord::{Chord, Keys, shown, stroke};
pub use sets::KeySet;
pub(crate) use strokes::{Order, Place, Strokes};

use crate::{input, texts, window};

/// Most changes that are kept, and the longest text of a command with its values.
const MOST_OWN: usize = 500;
const LONGEST_JOB: usize = 200;

/// The key set, and what is different from it: keys and the command each of them runs, or none if the
/// key was taken away.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyChoice {
    #[serde(deserialize_with = "crate::ui::or_default")]
    pub set: KeySet,
    #[serde(deserialize_with = "lenient")]
    pub own: BTreeMap<String, Option<String>>,
}

/// An entry that is no key or no command does not cost the others.
fn lenient<'de, D: Deserializer<'de>>(
    source: D,
) -> Result<BTreeMap<String, Option<String>>, D::Error> {
    let Value::Object(entries) = Value::deserialize(source)? else {
        return Ok(BTreeMap::new());
    };
    let entry = |(keys, job): (String, Value)| {
        let job = match job {
            Value::Null => None,
            Value::String(job) if is_job(&job) => Some(job),
            _ => return None,
        };
        // Written in one way only, so that no key stands there twice.
        let keys = Keys::read(&keys).filter(Keys::can_be_given)?;
        Some((keys.to_string(), job))
    };
    let entries = entries.into_iter().filter_map(entry);
    Ok(entries.take(MOST_OWN).collect())
}

/// Whether the text begins like a command with values. Whether the command exists is another
/// question: a newer version may know it.
pub(crate) fn is_job(text: &str) -> bool {
    let id = text.split(' ').next().unwrap_or_default();
    let is_id = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.';
    text.chars().count() <= LONGEST_JOB
        && !text.chars().any(char::is_control)
        && id
            .split_once('.')
            .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
        && id.chars().all(is_id)
}

/// What a key does: a command with values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Job {
    /// As it stands in the settings, for example `joint.step kind=toe …`.
    pub line: String,
}

impl Job {
    pub fn new(line: impl Into<String>) -> Self {
        Self { line: line.into() }
    }

    pub fn id(&self) -> &str {
        self.line.split(' ').next().unwrap_or_default()
    }

    /// Whether every value is asked for, also those that would be taken as they are.
    pub fn asks(&self) -> bool {
        self.line.ends_with(sets::ASKS)
    }

    /// The values behind the command.
    pub fn values(&self) -> &str {
        let line = self.line.strip_suffix(sets::ASKS).unwrap_or(&self.line);
        line.split_once(' ').map_or("", |(_, values)| values)
    }

    /// The line that the key stands for, with the word of the command instead of its id.
    pub fn typed(&self, specs: &[CommandSpec], language: Language) -> Option<String> {
        let spec = specs.iter().find(|spec| spec.id == self.id())?;
        Some(format!("{} {}", spec.word.get(language), self.values()))
    }

    /// `Versatz, Stirnversatz`: what the command is called, and what the key says besides it.
    pub fn label(&self, specs: &[CommandSpec], language: Language) -> String {
        let Some(spec) = specs.iter().find(|spec| spec.id == self.id()) else {
            return self.line.clone();
        };
        let mut label = spec.label.get(language).to_owned();
        for value in self.values().split(' ') {
            let Some((name, value)) = value.split_once('=') else {
                continue;
            };
            let Some(param) = spec.params.iter().find(|param| param.name == name) else {
                continue;
            };
            let choices = match param.kind {
                ParamKind::Choice(choices) | ParamKind::Choices(choices) => choices,
                _ => &[],
            };
            let choice = choices.iter().find(|choice| choice.key == value);
            let said = match (choice, param.kind) {
                (Some(choice), _) => texts::split_label(choice.label.get(language)).0.to_owned(),
                (None, ParamKind::Element | ParamKind::Elements) => {
                    let as_that = name == "like";
                    let said = if as_that {
                        texts::LIKE_CHOSEN
                    } else {
                        texts::WITH_CHOSEN
                    };
                    said.get(language).to_owned()
                }
                (None, ParamKind::Direction) => {
                    format!(
                        "{} {}",
                        texts::SQUARE_TO.get(language),
                        value.to_uppercase()
                    )
                }
                (None, _) => value.to_uppercase(),
            };
            label.push_str(", ");
            label.push_str(&said);
        }
        if self.asks() {
            label.push_str(sets::ASKS);
        }
        label
    }
}

/// All keys that do something now.
#[derive(Debug, Default)]
pub(crate) struct KeyMap {
    pub choice: KeyChoice,
    /// In the order of the set, then those that the commands bring along, then the own ones.
    entries: Vec<(Keys, Job)>,
}

impl KeyMap {
    pub fn new(choice: KeyChoice, specs: &[CommandSpec]) -> Self {
        let mut map = Self {
            entries: Self::usual(choice.set, specs),
            choice,
        };
        for (keys, job) in &map.choice.own {
            let Some(keys) = Keys::read(keys).filter(Keys::can_be_given) else {
                continue;
            };
            let job = job.as_ref().map(Job::new);
            let is_known = |job: &Job| specs.iter().any(|spec| spec.id == job.id());
            if job.as_ref().is_some_and(|job| !is_known(job)) {
                continue;
            }
            match (map.entries.iter().position(|(own, _)| *own == keys), job) {
                (Some(at), Some(job)) => {
                    if let Some(entry) = map.entries.get_mut(at) {
                        entry.1 = job;
                    }
                }
                (Some(at), None) => {
                    map.entries.remove(at);
                }
                (None, Some(job)) => map.entries.push((keys, job)),
                (None, None) => {}
            }
        }
        map
    }

    /// The keys of a set without anybody's changes.
    fn usual(set: KeySet, specs: &[CommandSpec]) -> Vec<(Keys, Job)> {
        let table = set.table().iter();
        let of_set = table.filter_map(|(keys, job)| Some((Keys::read(keys)?, Job::new(*job))));
        let mut entries: Vec<(Keys, Job)> = of_set.collect();
        for spec in specs {
            let keys = spec.shortcut.and_then(Keys::read);
            let keys = keys.filter(|keys| entries.iter().all(|(own, _)| own != keys));
            entries.extend(keys.map(|keys| (keys, Job::new(spec.id))));
        }
        entries.retain(|(_, job)| specs.iter().any(|spec| spec.id == job.id()));
        entries
    }

    pub fn job(&self, keys: &[Chord]) -> Option<&Job> {
        let mut entries = self.entries.iter();
        entries.find(|(own, _)| own.0 == keys).map(|(_, job)| job)
    }

    /// What can follow these keys: the rest of the keys and what they do.
    pub fn after<'a>(&'a self, begun: &'a [Chord]) -> impl Iterator<Item = (&'a [Chord], &'a Job)> {
        let entries = self.entries.iter();
        entries.filter_map(|(keys, job)| Some((keys.after(begun)?, job)))
    }

    /// All keys of a job.
    pub fn all_of<'a>(&'a self, job: &'a Job) -> impl Iterator<Item = &'a Keys> {
        let entries = self.entries.iter();
        entries
            .filter(move |(_, own)| own == job)
            .map(|(keys, _)| keys)
    }

    /// Every job that is more than the command alone and has a key, or had one in the set.
    pub fn special(&self, specs: &[CommandSpec]) -> Vec<Job> {
        let mut jobs: Vec<Job> = Vec::new();
        let usual = Self::usual(self.choice.set, specs);
        for (_, job) in self.entries.iter().chain(&usual) {
            if job.line != job.id() && !jobs.contains(job) {
                jobs.push(job.clone());
            }
        }
        jobs
    }

    /// The own keys whose command does not understand its values.
    pub fn without_sense(&self, specs: &[CommandSpec], context: &input::Context<'_>) -> Vec<&Keys> {
        let own = self.entries.iter().filter(|(keys, job)| {
            let is_own = self.choice.own.contains_key(&keys.to_string());
            let line = job.typed(specs, context.language);
            is_own && line.is_some_and(|line| input::is_for_a_key(specs, &line, context).is_err())
        });
        own.map(|(keys, _)| keys).collect()
    }

    /// The key to show beside a command: the first one that runs just this. A joint is known by the
    /// key of one of its kinds as well.
    pub fn of(&self, spec: &CommandSpec) -> Option<&Keys> {
        let with = |fits: &dyn Fn(&Job) -> bool| {
            let mut entries = self.entries.iter();
            entries.find(|(_, job)| fits(job)).map(|(keys, _)| keys)
        };
        let is_joint = spec.group == CommandGroup::Joint;
        with(&|job| job.line == spec.id).or_else(|| with(&|job| is_joint && job.id() == spec.id))
    }

    /// The same as printed on the keyboard.
    pub fn shown(&self, spec: &CommandSpec, language: Language) -> Option<String> {
        self.of(spec).map(|keys| keys.shown(language))
    }

    pub(crate) fn shown_if(
        &self,
        fits: impl Fn(&Job) -> bool,
        language: Language,
    ) -> Option<String> {
        let (keys, _) = self.entries.iter().find(|(_, job)| fits(job))?;
        Some(keys.shown(language))
    }

    // Changing

    /// Takes a key away from a job and gives it the new one, which somebody else may lose. Nothing changes,
    /// and it returns false, if that makes more differences from the set than are kept.
    pub fn replace(
        &mut self,
        old: Option<&Keys>,
        new: Option<&Keys>,
        job: &Job,
        specs: &[CommandSpec],
    ) -> bool {
        let before = self.choice.clone();
        if let Some(old) = old {
            self.change(old, None, specs);
        }
        if let Some(new) = new {
            self.change(new, Some(job), specs);
        }
        let is_kept = self.choice.own.len() <= MOST_OWN;
        if !is_kept {
            *self = Self::new(before, specs);
        }
        is_kept
    }

    fn change(&mut self, keys: &Keys, job: Option<&Job>, specs: &[CommandSpec]) {
        let usual = Self::usual(self.choice.set, specs);
        let usual = usual.iter().find(|(own, _)| own == keys);
        let mut choice = std::mem::take(&mut self.choice);
        if usual.map(|(_, job)| job) == job {
            choice.own.remove(&keys.to_string());
        } else {
            let job = job.map(|job| job.line.clone());
            choice.own.insert(keys.to_string(), job);
        }
        *self = Self::new(choice, specs);
    }

    /// The changes that touch a job: keys it got, and keys of the set that it lost.
    fn changes(&self, job: &Job, specs: &[CommandSpec]) -> Vec<String> {
        let usual = Self::usual(self.choice.set, specs);
        let own = self.choice.own.iter().filter(|(keys, now)| {
            let was_its = usual
                .iter()
                .any(|(own, usual)| own.to_string() == **keys && usual == job);
            was_its || now.as_deref() == Some(job.line.as_str())
        });
        own.map(|(keys, _)| keys.clone()).collect()
    }

    pub fn is_changed(&self, job: &Job, specs: &[CommandSpec]) -> bool {
        !self.choice.own.is_empty() && !self.changes(job, specs).is_empty()
    }

    /// Gives a job the keys of the set again.
    pub fn reset(&mut self, job: &Job, specs: &[CommandSpec]) {
        let changes = self.changes(job, specs);
        let mut choice = std::mem::take(&mut self.choice);
        for keys in changes {
            choice.own.remove(&keys);
        }
        *self = Self::new(choice, specs);
    }
}

/// Where a key stands in a printed table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPlace {
    /// Digits and letters, also with more keys behind them.
    Plain,
    /// Signs and keys such as Esc.
    Sign,
    Ctrl,
    Alt,
    Function,
}

/// One line of a table of keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyEntry {
    pub place: KeyPlace,
    /// As printed on the keyboard.
    pub keys: String,
    /// What the command is called, with the values that the key says.
    pub label: String,
    /// The word that starts the command.
    pub word: &'static str,
}

/// All keys of a set for these commands and those of the window, for the manual.
pub fn keys_of(set: KeySet, specs: &[CommandSpec], language: Language) -> Vec<KeyEntry> {
    let own = |spec: &CommandSpec| CommandSpec {
        shortcut: spec.shortcut.or_else(|| window::shortcut(spec.id)),
        ..*spec
    };
    let specs: Vec<CommandSpec> = specs.iter().chain(&window::COMMANDS).map(own).collect();
    let entries = KeyMap::usual(set, &specs).into_iter();
    let entries = entries.filter_map(|(keys, job)| {
        let spec = specs.iter().find(|spec| spec.id == job.id())?;
        Some(KeyEntry {
            place: keys.0.first()?.place(),
            keys: keys.shown(language),
            label: job.label(&specs, language),
            word: spec.word.get(language),
        })
    });
    entries.collect()
}

/// Whether a word of a command begins like this.
pub(crate) fn begins_a_word(specs: &[CommandSpec], typed: &str, language: Language) -> bool {
    specs.iter().any(|spec| {
        input::matches_start(spec.word.get(language), typed) || input::further_starts(spec, typed)
    })
}
