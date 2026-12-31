//! Lessons in the window: pieces of work in the real program, step by step. They see what was done by looking at the
//! drawing, and never hold anybody up. The behaviour is described in `docs/specs/lessons.md`.

mod built;
mod card;
mod data;
mod goal;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use frato_command::{CommandHost, Language, Text};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use built::Site;
pub(crate) use card::{Click, View};
use data::{LESSONS, Lesson, Step, Way};
pub(crate) use goal::Told;
use goal::{Found, Goal, Lies, Mend, Miss, Model, Timber, timbers};

use crate::snapshot::Snapshot;

/// How far somebody has come in the lessons, by their ids. What this version cannot read stays as it is.
pub(crate) type Progress = BTreeMap<String, Value>;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// How many steps are done.
    #[serde(deserialize_with = "crate::ui::or_default")]
    steps: usize,
    /// How many of those leave nothing in the drawing.
    #[serde(deserialize_with = "crate::ui::or_default")]
    told: usize,
    #[serde(deserialize_with = "crate::ui::or_default")]
    finished: bool,
    /// Where its drawing was saved last.
    #[serde(
        deserialize_with = "crate::ui::or_default",
        skip_serializing_if = "Option::is_none"
    )]
    file: Option<PathBuf>,
}

impl Kept {
    fn of(lesson: &Lesson, progress: &Progress) -> Self {
        let kept = progress.get(lesson.id);
        let kept = kept.and_then(|kept| Self::deserialize(kept).ok());
        let mut kept = kept.unwrap_or_default();
        kept.steps = kept.steps.min(lesson.steps.len());
        kept
    }

    fn put(&self, lesson: &Lesson, progress: &mut Progress) {
        if let Ok(Value::Object(own)) = serde_json::to_value(self)
            && *self != Self::of(lesson, progress)
        {
            // A newer version may keep more.
            let mut all = progress.get(lesson.id).and_then(Value::as_object).cloned();
            let all = all.get_or_insert_default();
            all.remove("file");
            all.extend(own);
            progress.insert(lesson.id.to_owned(), Value::Object(all.clone()));
        }
    }

    /// Taken up again it would only say that it is over.
    fn is_over(&self, lesson: &Lesson) -> bool {
        self.steps >= lesson.steps.len()
    }
}

/// What has to happen before a lesson goes on.
#[derive(Debug, PartialEq)]
pub(crate) enum Start {
    /// Nothing: its drawing is there.
    Here,
    /// Its file is to be opened.
    File(PathBuf),
    /// It needs an empty drawing.
    Fresh,
}

/// The drawing that is about to come.
#[derive(Debug)]
struct Awaited {
    lesson: &'static Lesson,
    /// The number of the one before it.
    before: u64,
    file: Option<PathBuf>,
    /// Without what is kept.
    afresh: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Lessons {
    /// The list of the lessons is open.
    pub is_choosing: bool,
    awaited: Option<Awaited>,
    running: Option<Running>,
    /// The drawing of the lesson that ran last, by its number.
    home: Option<(&'static Lesson, u64)>,
    is_folded: bool,
    /// How high the whole card was.
    height: f32,
    /// So much of the left side of the model lies under the card.
    pub covered: f32,
}

#[derive(Debug)]
struct Running {
    lesson: &'static Lesson,
    due: usize,
    told: usize,
    /// How much of the step that is due was told.
    seen: usize,
    /// Which of the things that the step builds is the first one that is missing.
    missing: usize,
    found: Found,
    /// The parts that were found once and may have been changed since.
    before: Found,
    /// The highest number when the step began. What was drawn since is a try at it.
    known: u64,
    /// The content of the drawing when it was looked at last, which also grows with what is worked out beside the window.
    looked_at: Option<u64>,
    /// The state of the drawing when the step began.
    begun_at: Option<u64>,
    selection: Vec<u64>,
    /// Somebody has chosen since, even if it is the same again.
    has_chosen: bool,
    /// So many steps were done in this file. If fewer hold at the first look, it has become something else.
    expected: Option<usize>,
    /// The step that was done last, until something else is changed.
    done: Option<usize>,
    miss: Option<Miss>,
    /// What differs came into the drawing, so taking the last change back can help.
    is_drawn: bool,
}

/// What the window has to do after a look at the drawing.
#[derive(Debug, PartialEq)]
pub(crate) enum Seen {
    /// Another drawing has taken the place of this lesson's.
    Left(Text),
    /// The file of this lesson, by its id, holds something else by now. It goes on in an empty drawing.
    Changed(&'static str),
}

impl Running {
    fn new(lesson: &'static Lesson, told: usize) -> Self {
        Self {
            lesson,
            due: 0,
            told,
            seen: 0,
            missing: 0,
            found: Found::new(),
            before: Found::new(),
            known: 0,
            looked_at: None,
            begun_at: None,
            selection: Vec::new(),
            has_chosen: false,
            expected: None,
            done: None,
            miss: None,
            is_drawn: false,
        }
    }

    fn step(&self) -> Option<&'static Step> {
        self.lesson.steps.get(self.due)
    }

    fn is_over(&self) -> bool {
        self.due >= self.lesson.steps.len()
    }

    fn way(&self) -> Option<&'static Way> {
        let ways = self.step()?.ways;
        // One line may build all that is missing.
        ways.get(self.seen.max(self.missing)).or(ways.last())
    }

    /// What has to be put right first.
    fn mend(&self) -> Option<Mend> {
        self.miss.as_ref().and_then(Miss::mend)
    }

    /// The line for what is due, or none if one of its parts is missing. It never draws a timber into another one.
    fn line(&self, snapshot: &Snapshot, language: Language) -> Option<String> {
        if let Some(mend) = self.mend() {
            let line = mend.line(snapshot, language)?;
            return self.fill(line);
        }
        let before = self.step()?.before;
        let before = before.filter(|_| self.seen == 0 && snapshot.document.undo.is_none());
        let line = before.or(self.way()?.line)?;
        self.with_numbers(line, language)
    }

    fn with_numbers(&self, text: Text, language: Language) -> Option<String> {
        self.fill(text.get(language).to_owned())
    }

    fn fill(&self, mut text: String) -> Option<String> {
        for (name, id) in &self.found {
            text = text.replace(&format!("{{{name}}}"), &id.to_string());
        }
        (!text.contains('{')).then_some(text)
    }

    /// Whether these are what is to be chosen.
    fn chose(&mut self, selection: &[u64]) {
        let Some(Step {
            goal: Goal::Told(all),
            ..
        }) = self.step()
        else {
            return;
        };
        if let Some(told @ Told::Chosen(names)) = all.get(self.seen) {
            let is_meant = |id: &u64| names.iter().any(|name| self.found.get(name) == Some(id));
            if !selection.is_empty() && selection.iter().all(is_meant) {
                self.tell(*told);
            }
        }
    }

    /// What has to be told next.
    fn next(&self) -> Option<&'static Told> {
        match self.step()?.goal {
            Goal::Told(all) => all.get(self.seen),
            _ => None,
        }
    }

    fn tell(&mut self, told: Told) {
        self.has_chosen |= told == Told::Ran("edit.select");
        let Some(Step {
            goal: Goal::Told(all),
            ..
        }) = self.step()
        else {
            return;
        };
        if all.get(self.seen) != Some(&told) {
            return;
        }
        self.seen += 1;
        self.done = None;
        if self.seen == all.len() {
            self.told += 1;
            self.looked_at = None;
        }
    }

    /// What was half told goes on although an earlier goal does not hold for now: a step was taken back, and it is
    /// to be done again.
    fn is_under_way(&self) -> bool {
        self.seen > 0 && self.way().and_then(|way| way.command) == Some("edit.redo")
    }

    fn look(&mut self, snapshot: &Snapshot, host: &dyn CommandHost) {
        if self.is_under_way() && snapshot.document.redo.is_none() {
            // Something else was done instead, and nothing is left to do again.
            self.seen = 0;
        }
        let content = snapshot.document.content;
        let state = snapshot.document.state;
        if self.is_over() || self.looked_at == Some(content) || !host.is_worked_out() {
            return;
        }
        let is_first = self.looked_at.is_none() && self.begun_at.is_none();
        self.looked_at = Some(content);
        let mut found = Found::new();
        let mut miss = None;
        let mut due = self.lesson.steps.len();
        let mut told = self.told;
        let mut missing = 0;
        let steps = self.lesson.steps;
        let timbers = timbers(snapshot, host);
        let views = host.constructions();
        for (index, step) in self.lesson.steps.iter().enumerate() {
            if let Goal::Told(_) = step.goal {
                if let Some(left) = told.checked_sub(1) {
                    told = left;
                    continue;
                }
                due = index;
                break;
            }
            let tried = if index == self.due || is_first {
                self.tried(step, snapshot)
            } else {
                self.changed(step)
            };
            let site = Site {
                views: &views,
                steps,
                index,
                found: &found,
                before: &self.before,
                due: if is_first { usize::MAX } else { self.due },
                timbers: &timbers,
            };
            let model = Model {
                snapshot,
                timbers: &timbers,
                found: &found,
                tried: &tried,
                is_due: index == self.due,
                site,
            };
            match step.goal.holds(&model) {
                Ok(more) => found.extend(more),
                Err(differs) => {
                    let is_other = self.is_for_later(index, &model);
                    miss = differs.filter(|miss| !is_other || miss.mend().is_some());
                    due = index;
                    if let Goal::Built(all) = step.goal {
                        missing = site.look(all).missing.unwrap_or(0);
                    }
                    break;
                }
            }
        }
        if miss.is_none() {
            let site = Site {
                views: &views,
                steps,
                index: due,
                found: &found,
                before: &self.before,
                due: usize::MAX,
                timbers: &timbers,
            };
            miss = site.too_many();
        }
        if due != self.due && self.is_under_way() {
            return;
        }
        let mut before = std::mem::take(&mut self.before);
        before.extend(&found);
        let site = Site {
            views: &views,
            steps,
            index: due,
            found: &found,
            before: &found,
            due: usize::MAX,
            timbers: &timbers,
        };
        site.forget(&mut before);
        self.before = before;
        self.found = found;
        self.missing = missing;
        let begins = due != self.due || is_first;
        if begins {
            self.done = due.checked_sub(1).filter(|_| due > self.due && !is_first);
            self.due = due;
            self.seen = 0;
            self.selection.clone_from(&snapshot.selection);
            self.has_chosen = false;
            self.known = if is_first {
                0
            } else {
                snapshot
                    .elements
                    .iter()
                    .map(|own| own.id)
                    .max()
                    .unwrap_or(0)
            };
            self.begun_at = Some(state);
        } else if self.begun_at != Some(state) {
            self.done = None;
        }
        // Whoever has just got to a step has not tried it yet.
        self.miss = miss.filter(|miss| self.done.is_none() || miss.mend().is_some());
        self.is_drawn = self.miss.is_some();
    }

    /// What was found for this step before, and what was drawn since it began.
    fn tried(&self, step: &Step, snapshot: &Snapshot) -> BTreeSet<u64> {
        let new = snapshot.elements.iter().map(|element| element.id);
        let new = new.filter(|id| *id > self.known);
        self.changed(step).into_iter().chain(new).collect()
    }

    fn changed(&self, step: &Step) -> BTreeSet<u64> {
        let Goal::Part(part) = &step.goal else {
            return BTreeSet::new();
        };
        let ids = part.finds.iter().filter_map(|name| self.before.get(name));
        ids.copied().collect()
    }

    /// Whether the newest timber is what a later step asks for, so that nothing has to be said about it here.
    fn is_for_later(&self, index: usize, model: &Model<'_>) -> bool {
        let Some(Goal::Part(own)) = self.lesson.steps.get(index).map(|step| &step.goal) else {
            return false;
        };
        let Some(newest) = model.tried.last() else {
            return false;
        };
        let later = self.lesson.steps.iter().skip(index + 1);
        let mut later = later.filter_map(|step| match &step.goal {
            Goal::Part(part) => Some(part),
            _ => None,
        });
        later.any(|part| {
            let lies_otherwise = part.lies != own.lies || matches!(part.lies, Lies::Any);
            lies_otherwise && part.is_like(*newest, model)
        })
    }
}

impl Lessons {
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// The command whose button is to be marked.
    pub fn pointed(&self) -> Option<&'static str> {
        let running = self.running.as_ref()?;
        let way = running.way().filter(|_| running.mend().is_none());
        way?.command
    }

    /// Something was done that leaves nothing in the drawing.
    pub fn tell(&mut self, told: Told) {
        if let Some(running) = &mut self.running {
            running.tell(told);
        }
    }

    /// Whether the step that is due waits for this.
    pub fn waits_for(&self, told: Told) -> bool {
        let running = self.running.as_ref();
        running.is_some_and(|running| running.next() == Some(&told))
    }

    /// The program refused a command. If it was the one that is asked for, the card says what to do differently.
    pub fn refused(&mut self, command: &str, params: &Value) {
        let Some(running) = &mut self.running else {
            return;
        };
        if let Some(Step {
            goal: Goal::Joints(joints),
            ..
        }) = running.step()
            && let Some(miss) = joints.refused(command, params, &running.found)
        {
            running.miss = Some(miss);
            running.is_drawn = false;
            running.done = None;
        }
    }

    /// Starts a lesson, or goes on with it where it was left.
    pub fn begin(
        &mut self,
        id: &str,
        afresh: bool,
        snapshot: &Snapshot,
        progress: &Progress,
    ) -> Start {
        self.is_choosing = false;
        let Some(lesson) = LESSONS.iter().find(|lesson| lesson.id == id) else {
            return Start::Here;
        };
        let kept = Kept::of(lesson, progress);
        let afresh = afresh || kept.is_over(lesson);
        let document = &snapshot.document;
        let is_its_file = kept.file.is_some() && kept.file == document.path;
        let is_here = is_its_file || self.is_home(lesson, document.drawing);
        if is_here && !afresh {
            if self.running.is_none() {
                let is_known = self.is_home(lesson, document.drawing);
                self.run(lesson, document.drawing, &kept, !is_known);
            }
            return Start::Here;
        }
        let file = kept.file.filter(|file| !afresh && file.is_file());
        self.awaited = Some(Awaited {
            lesson,
            before: document.drawing,
            file: file.clone(),
            afresh,
        });
        file.map_or(Start::Fresh, Start::File)
    }

    fn is_home(&self, lesson: &Lesson, drawing: u64) -> bool {
        let home = self.home.as_ref();
        home.is_some_and(|(own, there)| own.id == lesson.id && *there == drawing)
    }

    /// From a file it has to show first that it still holds what was done.
    fn run(&mut self, lesson: &'static Lesson, drawing: u64, kept: &Kept, is_from_file: bool) {
        self.home = Some((lesson, drawing));
        self.running = Some(Running {
            expected: is_from_file.then_some(kept.steps),
            ..Running::new(lesson, kept.told)
        });
    }

    /// Goes on with a lesson in the empty drawing that comes next, as if it had never been saved.
    pub fn await_empty(&mut self, id: &str, snapshot: &Snapshot) {
        let lesson = LESSONS.iter().find(|lesson| lesson.id == id);
        self.awaited = lesson.map(|lesson| Awaited {
            lesson,
            before: snapshot.document.drawing,
            file: None,
            afresh: false,
        });
    }

    /// Nobody waits for another drawing any more.
    pub fn give_up(&mut self) {
        self.awaited = None;
    }

    /// The file could not be opened, so the next time the steps are done again.
    pub fn file_failed(&mut self, progress: &mut Progress) {
        if let Some(Awaited {
            lesson,
            file: Some(_),
            ..
        }) = self.awaited.take()
        {
            let kept = Kept::of(lesson, progress);
            Kept { file: None, ..kept }.put(lesson, progress);
        }
    }

    /// Looks for the drawing that was awaited. Returns how many steps have to be done in it first.
    pub fn arrive(&mut self, snapshot: &Snapshot, progress: &mut Progress) -> Option<usize> {
        let document = &snapshot.document;
        let awaited = self.awaited.take_if(|own| own.before != document.drawing)?;
        let is_it = match &awaited.file {
            Some(file) => document.path.as_ref() == Some(file),
            None => document.path.is_none() && snapshot.is_blank(),
        };
        if !is_it {
            return None;
        }
        let mut kept = Kept::of(awaited.lesson, progress);
        if awaited.file.is_none() {
            kept.file = None;
        }
        if awaited.afresh {
            (kept.steps, kept.told) = (0, 0);
        }
        kept.put(awaited.lesson, progress);
        let is_from_file = awaited.file.is_some();
        self.run(awaited.lesson, document.drawing, &kept, is_from_file);
        awaited.file.is_none().then_some(kept.steps)
    }

    /// The lines of a finished step, for a drawing in which the program does it itself. None for what leaves nothing
    /// in the drawing.
    pub fn lines_of(
        &mut self,
        step: usize,
        snapshot: &Snapshot,
        host: &dyn CommandHost,
        language: Language,
    ) -> Vec<String> {
        let Some(running) = &mut self.running else {
            return Vec::new();
        };
        let timbers: Vec<Timber> = timbers(snapshot, host);
        let views = host.constructions();
        let mut found = Found::new();
        let steps = running.lesson.steps;
        for (index, step) in steps.iter().take(step).enumerate() {
            let model = Model {
                snapshot,
                site: Site {
                    views: &views,
                    steps,
                    index,
                    found: &found,
                    before: &Found::new(),
                    due: usize::MAX,
                    timbers: &timbers,
                },
                timbers: &timbers,
                found: &found,
                tried: &BTreeSet::new(),
                is_due: false,
            };
            if let Ok(more) = step.goal.holds(&model) {
                found.extend(more);
            }
        }
        running.found = found;
        let step = running.lesson.steps.get(step);
        let step = step.filter(|step| !matches!(step.goal, Goal::Told(_)));
        let lines = step.into_iter().flat_map(|step| step.ways);
        let lines = lines.filter_map(|way| running.with_numbers(way.line?, language));
        lines.collect()
    }

    /// Looks at the drawing if it has changed.
    pub fn look(
        &mut self,
        snapshot: &Snapshot,
        host: &dyn CommandHost,
        progress: &mut Progress,
    ) -> Option<Seen> {
        let document = &snapshot.document;
        let (home, drawing) = self.home?;
        if drawing != document.drawing {
            let is_awaited = self.awaited.is_some();
            return self
                .running
                .take()
                .filter(|_| !is_awaited)
                .map(|own| Seen::Left(own.lesson.name));
        }
        let mut kept = Kept::of(home, progress);
        let path = document.path.as_deref();
        if let Some(path) = path.filter(|path| kept.file.as_deref() != Some(*path)) {
            kept.file = Some(Path::to_path_buf(path));
        }
        if let Some(running) = &mut self.running {
            if std::mem::take(&mut running.has_chosen) || snapshot.selection != running.selection {
                running.selection.clone_from(&snapshot.selection);
                running.chose(&snapshot.selection);
            }
            running.look(snapshot, host);
            if running.looked_at.is_some()
                && let Some(expected) = running.expected.take()
                && (running.due < expected || expected == 0 && !snapshot.is_blank())
            {
                self.running = None;
                self.home = None;
                return Some(Seen::Changed(home.id));
            }
            // Before the first look nobody knows how far it is.
            if running.looked_at.is_some() {
                (kept.steps, kept.told) = (running.due, running.told);
                kept.finished |= running.is_over();
            }
        }
        kept.put(home, progress);
        None
    }

    pub fn end(&mut self) {
        self.running = None;
    }
}

#[cfg(test)]
mod tests;
