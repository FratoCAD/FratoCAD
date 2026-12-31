//! The page "Keys" of the settings: every command with its keys, a filter, and the way to give it another.

use egui::{
    Align2, Context, CursorIcon, Event, Rect, Role, Sense, Stroke, Ui, UiBuilder, WidgetInfo, vec2,
};
use frato_command::{Language, Message};

use crate::{
    input,
    keys::{self, Chord, Job, Keys, stroke},
    layout::ToolGroup,
    snapshot::Snapshot,
    texts,
    theme::{self, Theme, size, space, stroke as lines},
    widgets::{self, FieldLook, Rows},
};

const ROW: f32 = 32.0;

/// The new key of a job is being pressed.
#[derive(Debug)]
struct Capture {
    job: Job,
    /// The key it had, which goes when it gets the new one.
    old: Option<Keys>,
    pressed: Keys,
    /// The key pressed last cannot be given away.
    is_refused: bool,
    /// There are as many own keys as are kept.
    is_too_many: bool,
}

#[derive(Debug, Default)]
pub(super) struct KeyPage {
    search: String,
    /// A command with its values, typed to be given a key.
    line: String,
    missed: Option<Message>,
    capture: Option<Capture>,
    rows: Rows,
}

/// One line of the list of keys.
enum Line {
    Title(&'static str),
    Job(Job),
}

/// What somebody clicked in a line of the list.
enum Click {
    Change(Keys),
    Add,
    Reset,
}

impl KeyPage {
    /// Whether the next key is meant for a job.
    pub fn is_capturing(&self) -> bool {
        self.capture.is_some()
    }

    /// Asks for no key any more.
    pub fn leave(&mut self) {
        self.capture = None;
    }

    /// While a new key is asked for, every key is meant as that.
    pub fn capture_keys(&mut self, ctx: &Context, snapshot: &mut Snapshot) {
        let Some(capture) = &mut self.capture else {
            return;
        };
        let events = ctx.input_mut(|input| {
            let is_key = |event: &mut Event| {
                matches!(
                    event,
                    Event::Key { .. } | Event::Text(_) | Event::Copy | Event::Cut
                )
            };
            input.events.extract_if(.., is_key).collect::<Vec<_>>()
        });
        let mut at = 0;
        while at < events.len() {
            let Some(stroke) = stroke(events.get(at..).unwrap_or_default()) else {
                at += 1;
                continue;
            };
            at += stroke.events;
            if stroke.repeats {
                continue;
            }
            capture.is_too_many = false;
            match stroke.chord {
                Chord::ESCAPE => {
                    self.capture = None;
                    return;
                }
                Chord::BACKSPACE => {
                    capture.pressed.0.pop();
                    capture.is_refused = false;
                }
                Chord::ENTER if !capture.pressed.0.is_empty() => {
                    let (old, new) = (capture.old.as_ref(), Some(&capture.pressed));
                    let keys = &mut snapshot.keys;
                    if keys.replace(old, new, &capture.job, &snapshot.specs) {
                        self.capture = None;
                        return;
                    }
                    capture.is_too_many = true;
                }
                chord => {
                    let is_possible = chord.can_be_given() && !capture.pressed.is_full();
                    capture.is_refused = !is_possible;
                    if is_possible {
                        capture.pressed.0.push(chord);
                    }
                }
            }
        }
    }

    /// The filter, the list and the line below it. Returns the field of the filter.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        snapshot: &mut Snapshot,
        theme: &Theme,
        language: Language,
    ) -> egui::Response {
        let look = FieldLook {
            name: texts::FIND_KEY.get(language),
            hint: texts::FIND_KEY.get(language),
            unit: "",
            failed: false,
        };
        let width = ui.available_width();
        let found = ui.push_id("search", |ui| {
            widgets::text_field(ui, &mut self.search, width, look, theme)
        });
        if found.inner.changed() {
            self.rows.reveal(0);
        }
        ui.add_space(space::S);

        let bottom = 2.0 * size::FIELD + 2.0 * space::M;
        let list = ui.available_rect_before_wrap();
        let list = list.with_max_y((list.bottom() - bottom).max(list.top() + ROW));
        let lines = lines_of(snapshot, self.search.trim(), language);
        let mut clicked = None;
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ui.set_clip_rect(list.intersect(ui.clip_rect()));
            if lines.is_empty() {
                widgets::empty_state(ui, texts::NO_MATCH.get(language), theme);
            }
            self.rows.show(ui, "keys", ROW, lines.len(), |ui, index| {
                match lines.get(index) {
                    Some(Line::Title(title)) => {
                        let place = Rect::from_min_size(
                            ui.next_widget_position(),
                            vec2(ui.available_width(), ROW),
                        );
                        let (font, ink) = (theme::strong(theme::text::BODY), theme.ink_quiet);
                        let align = Align2::LEFT_BOTTOM;
                        let place = place.shrink2(vec2(0.0, 5.0));
                        widgets::text_in(ui.painter(), place, align, title, font, ink);
                        ui.allocate_space(vec2(ui.available_width(), ROW));
                    }
                    Some(Line::Job(job)) => {
                        let click = key_line(ui, job, snapshot, theme, language);
                        clicked = click.map(|click| (job.clone(), click)).or(clicked.take());
                    }
                    None => {}
                }
            });
        });
        let below = ui.max_rect().with_min_y(list.bottom() + space::S);
        ui.scope_builder(UiBuilder::new().max_rect(below), |ui| {
            if self.capture.is_some() {
                self.captured(ui, snapshot, theme, language);
            } else if let Some(job) = self.typed_line(ui, snapshot, theme, language) {
                clicked = Some((job, Click::Add));
            }
        });
        let mut ask = |job, old| {
            self.capture = Some(Capture {
                job,
                old,
                pressed: Keys::default(),
                is_refused: false,
                is_too_many: false,
            });
            // The field must not take the keys that are pressed now.
            ui.memory_mut(|memory| memory.stop_text_input());
        };
        match clicked {
            Some((job, Click::Change(keys))) => ask(job, Some(keys)),
            Some((job, Click::Add)) => ask(job, None),
            Some((job, Click::Reset)) => snapshot.keys.reset(&job, &snapshot.specs),
            None => {}
        }
        found.inner
    }

    /// What was pressed for the new key, and who has it now.
    fn captured(
        &mut self,
        ui: &mut Ui,
        snapshot: &mut Snapshot,
        theme: &Theme,
        language: Language,
    ) {
        let Some(capture) = &mut self.capture else {
            return;
        };
        let specs = &snapshot.specs;
        let ground = ui.max_rect();
        ui.painter()
            .rect_filled(ground, widgets::CORNER, theme.selection);
        let mut is_done = false;
        let mut takes_away = false;
        ui.scope_builder(
            UiBuilder::new().max_rect(ground.shrink2(vec2(space::L, 6.0))),
            |ui| {
                ui.horizontal(|ui| {
                    let label = capture.job.label(specs, language);
                    let ask = format!("{} {label}:", texts::NEW_KEY_FOR.get(language));
                    ui.label(egui::RichText::new(ask).color(theme.ink));
                    let pressed = if capture.pressed.0.is_empty() {
                        texts::PRESS_IT.get(language).to_owned()
                    } else {
                        capture.pressed.shown(language)
                    };
                    let pressed = egui::RichText::new(pressed).color(theme.ink);
                    ui.label(pressed.font(theme::strong(theme::text::BODY)));
                    let layout = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(layout, |ui| {
                        let cancel = texts::CANCEL.get(language);
                        is_done =
                            widgets::text_button(ui, theme, cancel, Some("Esc"), false).clicked();
                        if capture.old.is_some() {
                            let none = texts::WITHOUT_KEY.get(language);
                            takes_away =
                                widgets::text_button(ui, theme, none, None, false).clicked();
                        }
                    });
                });
                let told = told(capture, snapshot, language);
                ui.label(egui::RichText::new(told).color(theme.ink_quiet));
            },
        );
        if takes_away {
            let old = capture.old.as_ref();
            let keys = &mut snapshot.keys;
            is_done = keys.replace(old, None, &capture.job, &snapshot.specs);
            capture.is_too_many = !is_done;
        }
        if is_done {
            self.capture = None;
        }
    }

    /// A field for a whole line, so that any command with values can get a key.
    fn typed_line(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) -> Option<Job> {
        // What is wrong stands in place of the explanation, so that nothing moves.
        let (said, ink) = match &self.missed {
            Some(missed) => (missed.get(language), theme.error),
            None => (texts::KEY_FOR_LINE.get(language), theme.ink_quiet),
        };
        let said = egui::RichText::new(said).color(ink);
        ui.add(egui::Label::new(said).truncate());
        let mut is_asked = false;
        ui.horizontal(|ui| {
            let look = FieldLook {
                name: texts::KEY_FOR_LINE.get(language),
                hint: texts::LINE_EXAMPLE.get(language),
                unit: "",
                failed: self.missed.is_some(),
            };
            let width = (ui.available_width() * 0.55).max(120.0);
            let field = ui.push_id("line", |ui| {
                widgets::text_field(ui, &mut self.line, width, look, theme)
            });
            if field.inner.changed() {
                self.missed = None;
            }
            let label = texts::GIVE_KEY.get(language);
            is_asked = widgets::text_button(ui, theme, label, None, false).clicked();
        });
        if !is_asked || self.line.trim().is_empty() {
            return None;
        }
        let job = job_of(&self.line, snapshot, language);
        match job {
            Ok(job) => {
                self.line.clear();
                Some(job)
            }
            Err(message) => {
                self.missed = Some(message);
                None
            }
        }
    }
}

/// The job of a line that was typed like in the command line.
fn job_of(line: &str, snapshot: &Snapshot, language: Language) -> Result<Job, Message> {
    let context = snapshot.context(language, None);
    let read = input::is_for_a_key(&snapshot.specs, line, &context);
    read.map_err(|error| error.message)?;
    let command = input::command(&snapshot.specs, line, language);
    let Some((spec, end)) = command else {
        return Err(texts::NO_MATCH.into());
    };
    let values = line.get(end..).unwrap_or_default().trim();
    let job = if values.is_empty() {
        spec.id.to_owned()
    } else {
        format!("{} {values}", spec.id)
    };
    if keys::is_job(&job) {
        Ok(Job::new(job))
    } else {
        Err(texts::TOO_LONG.into())
    }
}

/// Who has the pressed key now, and what else there is to know.
fn told(capture: &Capture, snapshot: &Snapshot, language: Language) -> String {
    if capture.is_too_many {
        return texts::TOO_MANY_KEYS.get(language).to_owned();
    }
    if capture.is_refused {
        return texts::KEY_IS_FIXED.get(language).to_owned();
    }
    let pressed = &capture.pressed;
    let label = |job: &Job| job.label(&snapshot.specs, language);
    if let Some(job) = snapshot
        .keys
        .job(&pressed.0)
        .filter(|job| **job != capture.job)
    {
        return format!(
            "{} {}. {}",
            texts::HAS_IT_NOW.get(language),
            label(job),
            texts::ENTER_MOVES_IT.get(language)
        );
    }
    let shorter = (1..pressed.0.len()).filter_map(|count| pressed.0.get(..count));
    let mut before = shorter.filter_map(|keys| Some((keys, snapshot.keys.job(keys)?)));
    if let Some((first, job)) = before.next() {
        let first = keys::shown(first, language);
        return format!(
            "{first}: {}. {}",
            label(job),
            texts::OPENS_LIST.get(language)
        );
    }
    texts::ENTER_TAKES_IT.get(language).to_owned()
}

/// All commands by the group of their tools, and under each what has keys besides the plain command.
fn lines_of(snapshot: &Snapshot, typed: &str, language: Language) -> Vec<Line> {
    let mut groups: Vec<(&'static str, Vec<Job>)> = Vec::new();
    let special = snapshot.keys.special(&snapshot.specs);
    for spec in &snapshot.specs {
        let group = ToolGroup::of(spec).map_or(texts::WINDOW, ToolGroup::title);
        let group = group.get(language);
        let own = special.iter().filter(|job| job.id() == spec.id);
        let jobs = std::iter::once(Job::new(spec.id)).chain(own.cloned());
        let is_meant = |job: &Job| {
            let label = job.label(&snapshot.specs, language);
            let mut keys = snapshot.keys.all_of(job);
            let part = |text: &str| {
                let mut words = text.split(|c: char| !c.is_alphanumeric());
                input::matches_start(text, typed)
                    || words.any(|word| input::matches_start(word, typed))
            };
            typed.is_empty()
                || part(&label)
                || part(spec.word.get(language))
                || part(group)
                || keys.any(|keys| keys.shown(language).eq_ignore_ascii_case(typed))
        };
        let jobs: Vec<Job> = jobs.filter(is_meant).collect();
        if jobs.is_empty() {
            continue;
        }
        match groups.iter_mut().find(|(title, _)| *title == group) {
            Some((_, own)) => own.extend(jobs),
            None => groups.push((group, jobs)),
        }
    }
    let lines = groups.into_iter().flat_map(|(title, jobs)| {
        std::iter::once(Line::Title(title)).chain(jobs.into_iter().map(Line::Job))
    });
    lines.collect()
}

fn key_line(
    ui: &mut Ui,
    job: &Job,
    snapshot: &Snapshot,
    theme: &Theme,
    language: Language,
) -> Option<Click> {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
    let line = Stroke::new(lines::LINE, theme.line);
    ui.painter().hline(rect.x_range(), rect.bottom(), line);
    let label = job.label(&snapshot.specs, language);
    let name = rect.with_max_x(rect.left() + rect.width() * 0.5);
    let (align, ink) = (Align2::LEFT_CENTER, theme.ink);
    widgets::text_in(ui.painter(), name, align, &label, theme::body(), ink);
    let mut clicked = None;
    let place = rect.with_min_x(name.right() + space::M);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let builder = UiBuilder::new()
        .id_salt(&job.line)
        .max_rect(place)
        .layout(layout);
    ui.scope_builder(builder, |ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        for keys in snapshot.keys.all_of(job) {
            let shown = keys.shown(language);
            let says = format!("{label}: {shown}");
            if cap(ui, &shown, &says, texts::CHANGE_KEY.get(language), theme) {
                clicked = Some(Click::Change(keys.clone()));
            }
        }
        let says = format!("{label}: {}", texts::ADD_KEY.get(language));
        if cap(ui, "+", &says, texts::ADD_KEY.get(language), theme) {
            clicked = Some(Click::Add);
        }
        if snapshot.keys.is_changed(job, &snapshot.specs) {
            let reset = texts::RESET_KEY.get(language);
            let says = format!("{label}: {reset}");
            if widgets::link(ui, reset, (&says, &says), 22.0, theme) {
                clicked = Some(Click::Reset);
            }
        }
    });
    clicked
}

/// A key as a button.
fn cap(ui: &mut Ui, text: &str, says: &str, tip: &str, theme: &Theme) -> bool {
    let font = theme::small();
    let words = widgets::cut_text(ui.painter(), text, font, theme.ink, f32::INFINITY);
    let wanted = vec2((words.size().x + 14.0).max(24.0), 22.0);
    let (rect, response) = ui.allocate_exact_size(wanted, Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, widgets::CORNER, theme.raised);
    }
    let edge = Stroke::new(lines::LINE, theme.outline);
    painter.rect_stroke(rect, widgets::CORNER, edge, egui::StrokeKind::Inside);
    if response.has_focus() {
        widgets::focus_frame(painter, rect, theme);
    }
    painter.galley(rect.center() - words.size() / 2.0, words, theme.ink);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, says));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.on_hover_text(tip).clicked()
}
