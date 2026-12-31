//! Lessons: following them through the drawing, and doing what somebody clicks on their card.

use std::f64::consts::FRAC_PI_2;

use egui::{Context, Rect};
use frato_command::{CommandHost, Message, Text};
use serde_json::json;

use super::Ui;
use super::files::open_task;
use super::running::{Source, Task, from};
use crate::layout::{Content, ToolGroup};
use crate::lessons::{Click, Seen, Start, Told, View};
use crate::notices::Level;
use crate::prompt::Request;
use crate::theme::Theme;
use crate::{bar, notices, window};

/// Less than this, about 5 degrees, is a hand that shook.
const TURNED: f64 = 0.09;

const CHANGED: Text = Text::new(
    "The file of this lesson holds something else by now. It stays as it is, and the lesson goes on in an empty drawing.",
    "In der Datei dieser Übung ist inzwischen etwas anderes. Sie bleibt, wie sie ist, und die Übung geht in einer leeren \
     Zeichnung weiter.",
);

/// Asks the caller for the empty drawing that this lesson needs.
fn fresh(lesson: &str) -> Task {
    let params = json!({ window::LESSON: lesson });
    let id = window::LESSONS;
    from(Request { id, params }, Source::Other)
}

impl Ui {
    /// Where the view of the model looks once it is at rest, as yaw and pitch: a lesson may be waiting for it to be turned.
    /// `by_itself`: nobody has turned it, a drawing came in. True if somebody has.
    pub fn view_rests(&mut self, looks: [f64; 2], by_itself: bool) -> bool {
        let before = self.looked.replace(looks).unwrap_or(looks);
        let mut turned = looks
            .iter()
            .zip(before)
            .map(|(now, before)| (now - before).abs());
        let is_turned = turned.any(|angle| angle > TURNED) && !by_itself;
        if is_turned {
            self.lessons.tell(Told::Turned);
            let [_, pitch] = looks;
            // The button that looks from above has turned it as well, and that is not looking at it from the side.
            if pitch < FRAC_PI_2 - TURNED {
                self.lessons.tell(Told::Slanted);
            }
        }
        is_turned
    }

    /// So much of the left side of the model lies under the card of a lesson. The view keeps clear of it.
    pub fn covered(&self) -> f32 {
        self.lessons.covered
    }

    /// Looks how far the lesson is. In a new drawing it first does again what was done before.
    pub(super) fn follow_lesson(&mut self, host: &mut dyn CommandHost) {
        let progress = &mut self.settings.lessons;
        if let Some(steps) = self.lessons.arrive(&self.snapshot, progress) {
            let language = self.settings.language;
            for step in 0..steps {
                let lines = (self.lessons).lines_of(step, &self.snapshot, host, language);
                for line in lines {
                    self.play(host, line);
                    self.snapshot.refresh(host, &self.own_commands);
                }
            }
        }
        let progress = &mut self.settings.lessons;
        match self.lessons.look(&self.snapshot, host, progress) {
            Some(Seen::Left(name)) => {
                let message = Message::new(
                    format!(
                        "The lesson “{}” is waiting. Go on with “practise”.",
                        name.en
                    ),
                    format!("Die Übung „{}“ wartet. Weiter geht es mit „üben“.", name.de),
                );
                self.notices.add(Level::Remark, message);
            }
            Some(Seen::Changed(lesson)) => {
                self.notices.add(Level::Remark, CHANGED.into());
                self.lessons.await_empty(lesson, &self.snapshot);
                self.start(host, fresh(lesson));
            }
            None => {}
        }
        let is_free = self.prompt.run.is_none() && self.activity.is_none() && !self.is_busy();
        self.snapshot.pointed = self.lessons.pointed().filter(|_| is_free);
    }

    /// Runs a line as if it had been typed.
    fn play(&mut self, host: &mut dyn CommandHost, line: String) {
        self.prompt.write(line);
        let language = self.settings.language;
        if let Some(request) = self.prompt.submit(&self.snapshot, language) {
            self.start(host, from(request, Source::Bar));
        }
    }

    /// Whether the button of a command can be found in this window, at once or behind a tab.
    fn has_button(&self, command: &str) -> bool {
        let spec = self.snapshot.spec(command);
        let groups = spec.map(|spec| [ToolGroup::of(spec), ToolGroup::also(spec)]);
        let areas = self.settings.layout.areas.iter();
        let mut areas = areas.filter(|area| area.visible);
        areas.any(|area| match &area.content {
            Content::Tools { groups: own } => {
                let mut places = groups.iter().flatten().flatten();
                places.any(|group| own.contains(group))
            }
            Content::Title { commands } => commands.iter().any(|id| id == command),
            _ => false,
        })
    }

    /// The card at the corner of the model, and the list of the lessons over the window.
    pub(super) fn show_lessons(
        &mut self,
        ctx: &Context,
        viewport: Rect,
        theme: &Theme,
    ) -> Option<Click> {
        let language = self.settings.language;
        if self.lessons.is_choosing {
            let progress = &self.settings.lessons;
            return self.lessons.choose(ctx, progress, theme, language);
        }
        let pointed = self.lessons.pointed();
        let messages = ctx.memory(|memory| memory.area_rect(notices::id()));
        let view = View {
            snapshot: &self.snapshot,
            viewport,
            messages: messages.filter(|_| self.notices.is_shown()),
            has_button: pointed.is_some_and(|id| self.has_button(id)),
            theme,
            language,
        };
        self.lessons.show(ctx, view)
    }

    pub(super) fn follow_click(&mut self, ctx: &Context, host: &mut dyn CommandHost, click: Click) {
        match click {
            Click::Write(line) => {
                self.prompt.write(line);
                ctx.memory_mut(|memory| memory.request_focus(bar::id()));
            }
            Click::Play(line) => self.play(host, line),
            Click::Command(id) => {
                let spec = self.snapshot.spec(id).copied();
                let tasks = spec.map(|spec| self.begin(spec));
                for task in tasks.unwrap_or_default() {
                    self.start(host, task);
                }
            }
            Click::Leave => self.lessons.end(),
            Click::Choose => self.lessons.is_choosing = true,
            Click::Begin { lesson, afresh } => {
                self.lessons.fit(ctx.content_rect().size());
                let progress = &self.settings.lessons;
                match (self.lessons).begin(lesson, afresh, &self.snapshot, progress) {
                    Start::Here => {}
                    Start::File(path) => self.start(host, open_task("file.open", path)),
                    Start::Fresh => self.start(host, fresh(lesson)),
                }
            }
        }
    }
}
