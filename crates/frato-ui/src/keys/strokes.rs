//! What somebody has pressed so far, and what the keys of a frame come to. The rules stand in
//! `docs/specs/keys.md`.

use egui::{Event, Key};
use frato_command::{Language, Text};

use super::{Chord, Job, KeyMap, KeySet, Keys, begins_a_word, chord::Stroke, stroke};
use crate::{prompt::Prompt, snapshot::Snapshot, texts};

/// Commands that go one step further, and may do so again and again while their key is held down. The others
/// switch something, open something or change the drawing, once for each press.
const GO_ON: [&str; 8] = [
    "edit.undo",
    "edit.redo",
    "view.section_in",
    "view.section_out",
    "view.walk_on",
    "view.walk_back",
    "view.look_left",
    "view.look_right",
];

/// Where the keyboard is, and what the window is doing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    /// No command asks, the line is empty, and nobody writes elsewhere.
    pub is_idle: bool,
    /// Somebody writes, in the line or elsewhere.
    pub writes: bool,
    /// The command line has the keyboard, or nobody.
    pub in_line: bool,
    /// The line waits for a value that no elements are.
    pub asks_value: bool,
    /// The rows of a list have it.
    pub in_rows: bool,
    pub has_selection: bool,
    /// Elements are selected, or something else is chosen.
    pub has_chosen: bool,
    /// It closes a menu or ends what the clicks in the viewport are for.
    pub esc_is_taken: bool,
    pub language: Language,
}

/// A job to be done now, and the keys that say so.
#[derive(Debug, PartialEq)]
pub(crate) struct Order {
    pub job: Job,
    pub keys: Keys,
    /// Picked from the list, so nobody meant a word.
    pub is_certain: bool,
}

/// What came of the keys of a frame.
#[derive(Debug, Default)]
pub(crate) struct Taken {
    /// Goes on to whoever has the keyboard.
    pub kept: Vec<Event>,
    /// Waits for the next frame, because a command begins before it.
    pub rest: Vec<Event>,
    pub order: Option<Order>,
    /// The letters turned out to be the beginning of a word, which goes to the line. The letter behind
    /// them is in `kept`.
    pub word: Option<String>,
    /// A switch that was turned on by the first letter of that word.
    pub taken_back: Option<Job>,
}

#[derive(Debug, Default)]
pub(crate) struct Strokes {
    /// The keys so far. While there are any, their list is open.
    pub begun: Keys,
    /// Which entry of the list the arrows chose.
    pub marked: usize,
    /// The line was opened for words, by the space bar or a click.
    pub words: bool,
    /// The letters of the key that started the running command.
    pub started: Option<String>,
    /// The letters of a key that turned on a switch, and what turns it off again.
    pub can_take_back: Option<(String, Job)>,
    /// The key that did something last. As long as it is held down it does nothing else.
    down: Option<Chord>,
}

enum Step {
    /// The key goes on to whoever has the keyboard.
    Pass,
    /// The same, and it goes on with these letters to a word.
    Word(String),
    Drop,
    Run(Order),
}

impl Strokes {
    /// Whether a list of the jobs that begin with the keys pressed so far is open.
    pub fn is_open(&self) -> bool {
        !self.begun.0.is_empty()
    }

    pub fn close(&mut self) {
        self.begun = Keys::default();
        self.marked = 0;
    }

    /// Opens the list for keys that could be a word as well, so that Enter or the next letter decides.
    pub fn wait(&mut self, keys: Keys) {
        self.begun = keys;
        self.marked = 0;
    }

    /// Somebody went on with the mouse, so nobody is typing a word.
    pub fn forget(&mut self) {
        self.can_take_back = None;
    }

    /// What the empty line says.
    pub fn hint(&self, map: &KeyMap) -> Text {
        if !self.begun.0.is_empty() {
            texts::NEXT_KEY
        } else if self.words || map.choice.set != KeySet::Carpenter {
            texts::TYPE_A_COMMAND
        } else {
            texts::PRESS_A_KEY
        }
    }

    /// The entries of the open list: what can be done, and the keys that are left to it. The first keys
    /// can have a job of their own.
    pub fn list(&self, map: &KeyMap) -> Vec<(Job, Vec<Vec<Chord>>)> {
        if self.begun.0.is_empty() {
            return Vec::new();
        }
        let own = map.job(&self.begun.0);
        let mut list: Vec<_> = own
            .map(|job| (job.clone(), vec![vec![Chord::ENTER]]))
            .into_iter()
            .collect();
        for (rest, job) in map.after(&self.begun.0) {
            match list.iter_mut().find(|(known, _)| known == job) {
                Some((_, keys)) => keys.push(rest.to_vec()),
                None => list.push((job.clone(), vec![rest.to_vec()])),
            }
        }
        list
    }

    /// The keys of an entry of the list.
    pub fn with(&self, rest: &[Chord]) -> Keys {
        let rest = rest.iter().filter(|chord| **chord != Chord::ENTER);
        Keys(self.begun.0.iter().chain(rest).copied().collect())
    }

    /// Goes through the events of a frame up to the first key that does something.
    pub fn take(
        &mut self,
        mut events: Vec<Event>,
        snapshot: &Snapshot,
        mut place: Place,
        prompt: &Prompt,
    ) -> Taken {
        let mut taken = Taken::default();
        // What stands in the line now, with the letters of this frame.
        let mut typed = prompt.text.clone();
        let mut at = 0;
        while let Some(event) = events.get(at) {
            let Some(stroke) = stroke(events.get(at..).unwrap_or_default()) else {
                if matches!(event, Event::Key { pressed: false, .. }) {
                    self.down = None;
                }
                if matches!(event, Event::Text(_) | Event::Ime(_) | Event::Paste(_)) {
                    // From here on somebody writes a line.
                    self.close();
                    place.is_idle = false;
                    place.writes = true;
                    typed.push('_');
                }
                at += 1;
                continue;
            };
            let end = at + stroke.events;
            let now = Place {
                is_idle: place.is_idle && !self.words,
                ..place
            };
            let step = self.word_after_all(stroke, snapshot, now, (prompt, &typed));
            let step = step.unwrap_or_else(|| self.step(stroke, snapshot, now));
            match step {
                Step::Pass | Step::Word(_) => {
                    if let Step::Word(letters) = step {
                        taken.taken_back = self.can_take_back.take().map(|(_, job)| job);
                        if !letters.is_empty() {
                            taken.word = Some(letters + &prompt.text);
                        }
                        self.close();
                        self.started = None;
                        place.is_idle = false;
                        place.writes = true;
                    } else if place.in_line && ends_the_line(event) {
                        // What comes behind it belongs to the next question.
                        break;
                    }
                    if let Some(sign) = stroke.chord.written() {
                        typed.extend(sign.to_lowercase());
                        place.writes = true;
                    }
                    at = end;
                }
                Step::Drop => {
                    events.drain(at..end);
                }
                Step::Run(order) => {
                    self.close();
                    self.down = Some(stroke.chord);
                    taken.rest = events.split_off(end);
                    events.truncate(at);
                    taken.order = Some(order);
                    break;
                }
            }
        }
        taken.kept = events;
        taken
    }

    /// Whether the letter or sign goes on with the letters of a key to a word of a command, and is no answer to
    /// what that key began.
    fn word_after_all(
        &mut self,
        stroke: Stroke,
        snapshot: &Snapshot,
        place: Place,
        (prompt, typed): (&Prompt, &str),
    ) -> Option<Step> {
        let sign = stroke.chord.written();
        let Some(sign) = sign.filter(|_| !stroke.repeats) else {
            self.can_take_back = None;
            return None;
        };
        let letter: String = sign.to_lowercase().collect();
        let is_word = |word: &str| begins_a_word(&snapshot.specs, word, place.language);
        if place.is_idle {
            let letters = self.can_take_back.as_ref()?.0.clone();
            if is_word(&format!("{letters}{letter}")) {
                return Some(Step::Word(letters));
            }
            self.can_take_back = None;
            return None;
        }
        let letters = self.started.as_ref().filter(|_| place.in_line)?;
        let answer = format!("{typed}{letter}");
        // Without a letter it is a number so far: the minus of `l-treppe` could begin one.
        let is_answer = !answer.chars().any(char::is_alphabetic)
            || !prompt.is_untouched()
            || prompt.may_answer(&answer);
        (!is_answer && is_word(&format!("{letters}{answer}"))).then(|| Step::Word(letters.clone()))
    }

    fn step(&mut self, stroke: Stroke, snapshot: &Snapshot, place: Place) -> Step {
        let map = &snapshot.keys;
        let chord = stroke.chord;
        let sign = chord.written();
        let is_open = !self.begun.0.is_empty();
        if stroke.repeats && self.down == Some(chord) && (sign.is_some() || is_open) {
            return Step::Drop;
        }
        if is_open {
            if let Some(step) = self.in_list(chord, snapshot, place.language) {
                return step;
            }
            self.close();
        }
        if chord == Chord::ESCAPE {
            if self.words && !place.writes {
                self.words = false;
                return Step::Drop;
            }
            let is_free = place.is_idle && place.has_chosen && !place.esc_is_taken;
            let is_free = is_free && !stroke.repeats;
            let job = map.job(&[chord]).filter(|_| is_free);
            return job.map_or(Step::Pass, |job| run(job, Keys(vec![chord])));
        }
        let has_letters = map.choice.set == KeySet::Carpenter;
        if chord == Chord::SPACE && has_letters && place.is_idle && place.in_line {
            self.words = true;
            return Step::Drop;
        }
        let is_elsewhere = if sign.is_some() {
            !place.is_idle
        } else {
            place.writes && chord.belongs_to_text()
                || place.in_rows && chord.belongs_to_rows()
                || (place.asks_value || self.words) && chord.marks_text()
        };
        if is_elsewhere {
            return Step::Pass;
        }
        let job = map.job(&[chord]);
        if stroke.repeats && job.is_some_and(|job| !GO_ON.contains(&job.id())) {
            return Step::Drop;
        }
        // With nothing selected there is nothing that others could be like.
        let can_follow = |job: &Job| place.has_selection || job.id() != "edit.select_like";
        let can_follow = map
            .after(&[chord])
            .any(|(_, next)| job.is_none() || can_follow(next));
        let begins = can_follow && place.is_idle;
        match (job, sign) {
            (Some(job), _) if !begins => run(job, Keys(vec![chord])),
            _ if begins => {
                self.begun = Keys(vec![chord]);
                self.down = Some(chord);
                Step::Drop
            }
            // `3` alone does nothing, but `3d` is a word.
            (_, Some(sign))
                if has_letters
                    && sign.is_ascii_digit()
                    && !begins_a_word(&snapshot.specs, &sign.to_string(), place.language) =>
            {
                Step::Drop
            }
            (_, Some(_)) => Step::Word(String::new()),
            (_, None) => Step::Pass,
        }
    }

    /// A key while the list is open. `None` if it has nothing to do with the list.
    fn in_list(&mut self, chord: Chord, snapshot: &Snapshot, language: Language) -> Option<Step> {
        let map = &snapshot.keys;
        let count = self.list(map).len().max(1);
        match chord {
            Chord::ESCAPE => {
                self.close();
                return Some(Step::Drop);
            }
            Chord::DOWN => {
                self.marked = (self.marked + 1) % count;
                return Some(Step::Drop);
            }
            Chord::UP => {
                self.marked = self.marked.checked_sub(1).unwrap_or(count - 1);
                return Some(Step::Drop);
            }
            Chord::BACKSPACE => {
                self.begun.0.pop();
                self.marked = 0;
                return Some(Step::Drop);
            }
            Chord::ENTER => {
                let (job, keys) = self.list(map).into_iter().nth(self.marked)?;
                return Some(Step::Run(Order {
                    job,
                    keys: self.with(keys.first()?),
                    is_certain: true,
                }));
            }
            _ => {}
        }
        let keys = self.with(&[chord]);
        if map.after(&keys.0).next().is_some() {
            self.begun = keys;
            self.marked = 0;
            self.down = Some(chord);
            return Some(Step::Drop);
        }
        if let Some(job) = map.job(&keys.0) {
            return Some(run(job, keys));
        }
        // Behind keys that write nothing, such as Ctrl+A, it is a new beginning.
        let (sign, before) = (chord.written()?, self.begun.written()?);
        let is_word = begins_a_word(&snapshot.specs, &format!("{before}{sign}"), language);
        if !is_word && map.after(&self.begun.0).next().is_none() {
            // The keys are complete and only wait for Enter, so the next one is a new beginning.
            return None;
        }
        let is_digits = sign.is_ascii_digit() && before.chars().all(|c| c.is_ascii_digit());
        if !is_word && is_digits {
            // No line begins like this, so it was a key by mistake.
            return Some(Step::Drop);
        }
        Some(Step::Word(before))
    }
}

fn run(job: &Job, keys: Keys) -> Step {
    Step::Run(Order {
        job: job.clone(),
        keys,
        is_certain: false,
    })
}

/// Enter and what else makes the command line go on to something new.
fn ends_the_line(event: &Event) -> bool {
    let Event::Key { key, .. } = event else {
        return false;
    };
    matches!(key, Key::Enter | Key::Escape | Key::Tab)
}
