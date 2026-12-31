//! What a lesson shows: the card at the corner of the model, and the list of all lessons. Nothing of the card takes
//! the keyboard from the command line, so its buttons are not those of [`widgets`].

use egui::{
    Align, Align2, Area, Context, CursorIcon, FontId, Frame, Id, Layout, Margin, Order, Rect, Role,
    Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use frato_command::{Language, Text};

use super::{Goal, Kept, LESSONS, Lesson, Lessons, Progress, Running};
use crate::{
    dialogs,
    icons::{self, Icon},
    snapshot::Snapshot,
    theme::{self, Theme, size, space, stroke},
    widgets::{self, CORNER},
};

const WIDTH: f32 = 300.0;
/// Narrower than this there is no room for a card at all.
const LEAST: f32 = 150.0;
const PADDING: f32 = 10.0;
/// In a window that is lower or narrower than this the card is folded at first.
const ROOMY: Vec2 = vec2(900.0, 560.0);
const ROW: f32 = 58.0;

const LESSONS_TITLE: Text = Text::new("Practise", "Üben");
const LESSONS_TELL: Text = Text::new(
    "Each lesson leads through one piece of work on a real drawing. You can leave and go on whenever you like.",
    "Jede Übung führt durch eine Arbeit an einer echten Zeichnung. Du kannst jederzeit aufhören und später weitermachen.",
);
const NOT_YET: Text = Text::new("not yet", "noch nicht");
const FINISHED: Text = Text::new("done", "geschafft");
const AFRESH: Text = Text::new("Start over", "Von vorn");
const SHOW: Text = Text::new("Show me", "Zeig es mir");
const BACK: Text = Text::new("Undo", "Rückgängig");
const LEAVE: Text = Text::new("End", "Beenden");
const FOLD: Text = Text::new("Fold the lesson", "Übung einklappen");
const UNFOLD: Text = Text::new("Unfold the lesson", "Übung ausklappen");
const BY_LINE: Text = Text::new("or type this line:", "oder tippe diese Zeile:");
const ONLY_LINE: Text = Text::new("Type this line:", "Tippe diese Zeile:");
const LINE: Text = Text::new("Line to type", "Zeile zum Tippen");
const TAKES_LINE: Text = Text::new(
    "Puts the line into the command line. Enter runs it.",
    "Schreibt die Zeile in die Befehlszeile. Enter führt sie aus.",
);
const SHOWS: Text = Text::new(
    "The program does this step. It can be taken back.",
    "Das Programm macht diesen Schritt. Er lässt sich zurücknehmen.",
);
const TAKES_BACK: Text = Text::new(
    "Takes back the last change to the drawing.",
    "Nimmt die letzte Änderung an der Zeichnung zurück.",
);
const LEAVES: Text = Text::new(
    "Ends the lesson. The drawing stays as it is, and you can go on later.",
    "Beendet die Übung. Die Zeichnung bleibt, wie sie ist, und du kannst später weitermachen.",
);
const OVER: Text = Text::new("Finished", "Fertig");
const TO_MANUAL: Text = Text::new("Manual", "Handbuch");
const OTHERS: Text = Text::new("Next lesson", "Nächste Übung");

fn step_of(at: usize, all: usize) -> Text2 {
    Text2(
        format!("Step {at} of {all}"),
        format!("Schritt {at} von {all}"),
    )
}

/// A text with numbers in it, English and German.
struct Text2(String, String);

impl Text2 {
    fn get(self, language: Language) -> String {
        match language {
            Language::English => self.0,
            Language::German => self.1,
        }
    }
}

/// What somebody clicked on the card or in the list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Click {
    /// This line goes to the command line and waits there.
    Write(String),
    /// This line is run.
    Play(String),
    Command(&'static str),
    Leave,
    Choose,
    Begin {
        lesson: &'static str,
        afresh: bool,
    },
}

/// What the card needs to know of the window.
#[derive(Clone, Copy)]
pub(crate) struct View<'a> {
    pub snapshot: &'a Snapshot,
    /// The model, and the messages that lie on it.
    pub viewport: Rect,
    pub messages: Option<Rect>,
    /// The button of the command that is pointed to can be found in this window.
    pub has_button: bool,
    pub theme: &'a Theme,
    pub language: Language,
}

impl Lessons {
    /// A small window begins with a folded card.
    pub fn fit(&mut self, window: Vec2) {
        self.is_folded = window.x < ROOMY.x || window.y < ROOMY.y;
    }

    /// The card of the lesson that is running.
    pub fn show(&mut self, ctx: &Context, view: View<'_>) -> Option<Click> {
        self.covered = 0.0;
        let running = self.running.as_ref()?;
        let mut room = view.viewport.shrink(space::M);
        // The view says there how it shows the model; see the messages.
        if view.viewport.height() >= size::SIGNS * 4.0 {
            room.min.y += size::SIGNS - space::M;
        }
        let width = WIDTH.min(room.width());
        if width < LEAST || room.height() < size::BUTTON {
            return None;
        }
        let own = Rect::from_min_size(room.min, vec2(width, self.height.max(size::BUTTON)));
        let is_covered = view
            .messages
            .is_some_and(|messages| messages.intersects(own));
        let covered = width + space::M;
        if !self.is_folded && covered < view.viewport.width() * 0.4 {
            self.covered = covered;
        }
        // A message is read first. The card opens again by itself.
        let is_folded = self.is_folded || is_covered;
        let mut clicked = None;
        let mut turns = false;
        let shown = Area::new(Id::unique("frato lesson"))
            .order(Order::Middle)
            .fixed_pos(room.min)
            .constrain_to(room)
            .show(ctx, |ui| {
                let frame = Frame::new()
                    .fill(view.theme.panel)
                    .stroke(Stroke::new(stroke::LINE, view.theme.outline))
                    .corner_radius(CORNER)
                    .inner_margin(Margin::same(PADDING as i8));
                frame.show(ui, |ui| {
                    ui.set_max_width(width - 2.0 * PADDING);
                    if !is_folded {
                        ui.set_min_width(width - 2.0 * PADDING);
                    }
                    ui.spacing_mut().item_spacing = vec2(space::S, space::S);
                    turns = header(ui, running, is_folded, view);
                    if is_folded {
                        return;
                    }
                    let most = (room.height() - 2.0 * PADDING - size::BUTTON - space::S).max(20.0);
                    egui::ScrollArea::vertical()
                        .id_salt("lesson")
                        .max_height(most)
                        // Otherwise it keeps the height of the step before.
                        .min_scrolled_height(most)
                        .show(ui, |ui| {
                            clicked = if running.is_over() {
                                ending(ui, running.lesson, view)
                            } else {
                                due(ui, running, view)
                            };
                        });
                });
            });
        if !is_folded {
            self.height = shown.response.rect.height();
        }
        if turns {
            self.is_folded = !is_folded;
            ctx.request_repaint();
        }
        clicked
    }

    /// The list of all lessons over the window. None as long as nobody has chosen.
    pub fn choose(
        &mut self,
        ctx: &Context,
        progress: &Progress,
        theme: &Theme,
        language: Language,
    ) -> Option<Click> {
        let mut clicked = None;
        let is_open = dialogs::dialog(
            ctx,
            "frato lessons",
            LESSONS_TITLE.get(language),
            theme,
            language,
            |ui| {
                paragraph(
                    ui,
                    LESSONS_TELL.get(language),
                    theme::body(),
                    theme.ink_quiet,
                );
                ui.add_space(space::M);
                ui.spacing_mut().item_spacing.y = space::S;
                for lesson in &LESSONS {
                    let kept = Kept::of(lesson, progress);
                    clicked = row(ui, lesson, &kept, theme, language).or(clicked.take());
                }
            },
        );
        self.is_choosing &= is_open && clicked.is_none();
        clicked
    }
}

/// Which lesson, how far, and the way to fold the card. Returns whether that was clicked.
fn header(ui: &mut Ui, running: &Running, is_folded: bool, view: View<'_>) -> bool {
    let View {
        theme, language, ..
    } = view;
    let all = running.lesson.steps.len();
    let place = if running.is_over() {
        OVER.get(language).to_owned()
    } else {
        step_of(running.due + 1, all).get(language)
    };
    // Folded, the step says more than the lesson.
    let name = match running.step().filter(|_| is_folded) {
        Some(step) => step.title.get(language),
        None => running.lesson.name.get(language),
    };
    let mut width = ui.available_width();
    if is_folded {
        let wide = |text: &str, font: FontId| {
            let galley = ui
                .painter()
                .layout_no_wrap(text.to_owned(), font, theme.ink);
            galley.size().x
        };
        let words = wide(name, theme::strong(theme::text::BODY)) + wide(&place, theme::small());
        // The sign and what is left free beside it and between the words, and a point against rounding.
        width = width.min(words.ceil() + 12.0 + 3.0 * space::M + 1.0);
    }
    let (rect, response) = ui.allocate_exact_size(vec2(width, 20.0), Sense::CLICK);
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect.expand(3.0), CORNER, theme.raised);
    }
    let sign = Rect::from_center_size(pos2(rect.right() - 7.0, rect.center().y), Vec2::splat(10.0));
    let (middle, tip) = if is_folded {
        (sign.bottom() - 2.0, sign.top() + 2.0)
    } else {
        (sign.top() + 2.0, sign.bottom() - 2.0)
    };
    let line = Stroke::new(stroke::ICON, theme.ink);
    let point = pos2(sign.center().x, middle);
    for side in [sign.left(), sign.right()] {
        painter.line_segment([pos2(side, tip), point], line);
    }
    let words = rect.with_max_x(sign.left() - space::M);
    let font = theme::small();
    let align = Align2::RIGHT_CENTER;
    let at = widgets::text_in(painter, words, align, &place, font, theme.ink_quiet);
    let words = words.with_max_x((at.left() - space::M).max(words.left()));
    let font = theme::strong(theme::text::BODY);
    widgets::text_in(painter, words, Align2::LEFT_CENTER, name, font, theme.ink);
    let label = if is_folded { UNFOLD } else { FOLD }.get(language);
    let said = format!("{label}: {name}, {place}");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &said));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.on_hover_text(label).clicked()
}

fn due(ui: &mut Ui, running: &Running, view: View<'_>) -> Option<Click> {
    let View {
        snapshot,
        theme,
        language,
        ..
    } = view;
    let step = running.step()?;
    let mut clicked = None;
    let done = running.done.and_then(|done| running.lesson.steps.get(done));
    if let Some(done) = done {
        let (icon, text) = (Icon::Check, done.done.get(language));
        signed(ui, icon, text, theme);
    }
    ui.add_space(space::HAIR);
    let title = step.title.get(language);
    paragraph(ui, title, theme::strong(theme::text::TITLE), theme.ink);
    let text = running.with_numbers(step.text, language);
    // Without the part that it names it is not this step's turn.
    let text = text.unwrap_or_else(|| step.text.get(language).to_owned());
    paragraph(ui, &text, theme::body(), theme.ink);
    if let Some(miss) = &running.miss {
        signed(ui, Icon::Remark, &miss.say(language), theme);
    }
    let line = running.line(snapshot, language);
    let command = running.way().and_then(|way| way.command);
    let spec = command.and_then(|id| snapshot.spec(id));
    let spec = spec.filter(|_| view.has_button);
    if let Some(spec) = spec {
        ui.add_space(space::HAIR);
        let word = spec.word.get(language);
        if tool(
            ui,
            Icon::of(spec.id, word),
            word,
            spec.label.get(language),
            theme,
        ) {
            clicked = Some(Click::Command(spec.id));
        }
    }
    if let Some(line) = &line {
        // Without a command the text itself says what to click.
        let is_built = matches!(step.goal, Goal::Built(_));
        let is_only = spec.is_none() && (command.is_some() || is_built);
        let before = match running.mend() {
            Some(mend) => mend.says(),
            None if is_only => ONLY_LINE,
            None => BY_LINE,
        };
        paragraph(ui, before.get(language), theme::small(), theme.ink_quiet);
        if typed(ui, line, theme, language) {
            clicked = Some(Click::Write(line.clone()));
        }
    }
    ui.add_space(space::S);
    ui.horizontal_wrapped(|ui| {
        if let Some(line) = line
            && button(ui, SHOW, Some(SHOWS), theme, language)
        {
            clicked = Some(Click::Play(line));
        }
        // Anywhere else it would take back what somebody has made for themselves.
        let can_help = running.is_drawn && snapshot.document.undo.is_some();
        if can_help && button(ui, BACK, Some(TAKES_BACK), theme, language) {
            clicked = Some(Click::Command("edit.undo"));
        }
        if button(ui, LEAVE, Some(LEAVES), theme, language) {
            clicked = Some(Click::Leave);
        }
    });
    clicked
}

fn ending(ui: &mut Ui, lesson: &'static Lesson, view: View<'_>) -> Option<Click> {
    let View {
        theme, language, ..
    } = view;
    let mut clicked = None;
    let done = lesson.steps.last().map(|step| step.done);
    let done = done.map_or("", |done| done.get(language));
    signed(ui, Icon::Check, done, theme);
    for text in [lesson.learned, lesson.goes_on] {
        paragraph(ui, text.get(language), theme::body(), theme.ink);
    }
    ui.add_space(space::S);
    ui.horizontal_wrapped(|ui| {
        if view.snapshot.spec(crate::window::MANUAL).is_some()
            && button(ui, TO_MANUAL, None, theme, language)
        {
            clicked = Some(Click::Command(crate::window::MANUAL));
        }
        let at = LESSONS.iter().position(|own| own.id == lesson.id);
        let next = at.and_then(|at| LESSONS.get(at + 1));
        if next.is_some() && button(ui, OTHERS, next.map(|own| own.name), theme, language) {
            clicked = Some(Click::Choose);
        }
        if button(ui, LEAVE, None, theme, language) {
            clicked = Some(Click::Leave);
        }
    });
    clicked
}

fn row(
    ui: &mut Ui,
    lesson: &'static Lesson,
    kept: &Kept,
    theme: &Theme,
    language: Language,
) -> Option<Click> {
    let mut clicked = None;
    let has_begun = kept.steps > 0 && !kept.is_over(lesson);
    ui.horizontal(|ui| {
        let own = if has_begun {
            button_width(ui, AFRESH.get(language)) + space::M
        } else {
            0.0
        };
        let size = vec2((ui.available_width() - own).max(100.0), ROW);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let painter = ui.painter();
        let (fill, edge) = if response.hovered() {
            (theme.raised, theme.ink)
        } else {
            (theme.field, theme.outline)
        };
        painter.rect_filled(rect, CORNER, fill);
        let edge = Stroke::new(stroke::LINE, edge);
        painter.rect_stroke(rect, CORNER, edge, StrokeKind::Inside);
        if response.has_focus() {
            widgets::focus_frame(painter, rect, theme);
        }
        let words = rect.shrink2(vec2(space::L, space::M));
        let state = if has_begun {
            step_of(kept.steps + 1, lesson.steps.len()).get(language)
        } else if kept.finished {
            FINISHED.get(language).to_owned()
        } else {
            NOT_YET.get(language).to_owned()
        };
        let state = format!("{} min · {state}", lesson.minutes);
        let (upper, lower) = words.split_top_bottom_at_fraction(0.5);
        let (font, quiet) = (theme::small(), theme.ink_quiet);
        let align = Align2::RIGHT_CENTER;
        let at = widgets::text_in(painter, upper, align, &state, font.clone(), quiet);
        let upper = upper.with_max_x((at.left() - space::M).max(upper.left()));
        let name = lesson.name.get(language);
        let strong = theme::strong(theme::text::TITLE);
        let align = Align2::LEFT_CENTER;
        widgets::text_in(painter, upper, align, name, strong, theme.ink);
        let gives = lesson.gives.get(language);
        widgets::text_in(painter, lower, align, gives, font, quiet);
        response
            .widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{name}, {state}")));
        let begin = |afresh| Click::Begin {
            lesson: lesson.id,
            afresh,
        };
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        if response.on_hover_text(gives).clicked() {
            clicked = Some(begin(false));
        }
        if has_begun {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, AFRESH, None, theme, language) {
                    clicked = Some(begin(true));
                }
            });
        }
    });
    clicked
}

fn paragraph(ui: &mut Ui, text: &str, font: FontId, ink: egui::Color32) {
    let galley = ui
        .painter()
        .layout(text.to_owned(), font, ink, ui.available_width());
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), galley.size().y), Sense::hover());
    ui.painter().galley(rect.min, galley, ink);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
}

/// A sentence with a sign before it, on a ground of its own: what was done, or what still differs.
fn signed(ui: &mut Ui, icon: Icon, text: &str, theme: &Theme) {
    let frame = Frame::new()
        .fill(theme.raised)
        .corner_radius(CORNER)
        .inner_margin(Margin::symmetric(6, 5));
    frame.show(ui, |ui| {
        let ink = theme.ink;
        widgets::paragraph(ui, Some((icon, theme.rule_ink)), text, ink, 0.0);
    });
}

/// The picture and the word of a tool, as they stand on its button.
fn tool(ui: &mut Ui, icon: Icon, word: &str, label: &str, theme: &Theme) -> bool {
    let (font, ink) = (theme::body(), theme.ink);
    let galley = widgets::cut_text(ui.painter(), word, font, ink, ui.available_width() - 50.0);
    let size = vec2(size::ICON + galley.size().x + 3.0 * space::M, size::BUTTON);
    let (rect, response) = ui.allocate_exact_size(size, Sense::CLICK);
    let painter = ui.painter();
    let fill = if response.hovered() {
        theme.raised
    } else {
        theme.field
    };
    painter.rect_filled(rect, CORNER, fill);
    // The same frame as around the button that is meant.
    widgets::focus_frame(painter, rect, theme);
    let centre = pos2(rect.left() + space::M + size::ICON / 2.0, rect.center().y);
    let square = Rect::from_center_size(centre, Vec2::splat(size::ICON));
    icons::paint(painter, square, icon, ink);
    let at = pos2(
        square.right() + space::M,
        rect.center().y - galley.size().y / 2.0,
    );
    painter.galley(at, galley, ink);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{word}: {label}")));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.on_hover_text(label).clicked()
}

/// The line to type. It looks like the field it goes to.
fn typed(ui: &mut Ui, line: &str, theme: &Theme, language: Language) -> bool {
    let width = ui.available_width();
    let room = width - 2.0 * space::M;
    let galley = (ui.painter()).layout(line.to_owned(), theme::body(), theme.ink, room);
    let size = vec2(width, galley.size().y + 2.0 * space::S + space::HAIR);
    let (rect, response) = ui.allocate_exact_size(size, Sense::CLICK);
    let painter = ui.painter();
    painter.rect_filled(rect, CORNER, theme.field);
    let edge = if response.hovered() {
        theme.ink
    } else {
        theme.outline
    };
    let edge = Stroke::new(stroke::LINE, edge);
    painter.rect_stroke(rect, CORNER, edge, StrokeKind::Inside);
    let at = pos2(
        rect.left() + space::M,
        rect.center().y - galley.size().y / 2.0,
    );
    painter.galley(at, galley, theme.ink);
    let label = LINE.get(language);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{label}: {line}")));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.on_hover_text(TAKES_LINE.get(language)).clicked()
}

fn button_width(ui: &Ui, label: &str) -> f32 {
    let ink = egui::Color32::PLACEHOLDER;
    let words = widgets::cut_text(ui.painter(), label, theme::body(), ink, f32::INFINITY);
    words.size().x + 2.0 * space::M + space::S
}

fn button(ui: &mut Ui, label: Text, tip: Option<Text>, theme: &Theme, language: Language) -> bool {
    let label = label.get(language);
    let size = vec2(button_width(ui, label), size::FIELD);
    // Not `Sense::click`: that could take the keyboard from the command line.
    let (rect, response) = ui.allocate_exact_size(size, Sense::CLICK);
    let painter = ui.painter();
    painter.rect_filled(rect, CORNER, theme.raised);
    let edge = if response.hovered() {
        theme.ink
    } else {
        theme.outline
    };
    let edge = Stroke::new(stroke::LINE, edge);
    painter.rect_stroke(rect, CORNER, edge, StrokeKind::Inside);
    let align = Align2::CENTER_CENTER;
    widgets::text_in(painter, rect, align, label, theme::body(), theme.ink);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let response = match tip {
        Some(tip) => response.on_hover_text(tip.get(language)),
        None => response,
    };
    response.clicked()
}
