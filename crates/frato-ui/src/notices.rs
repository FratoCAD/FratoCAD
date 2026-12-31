use std::collections::BTreeSet;

use egui::{
    Align2, Area, Context, CornerRadius, Frame, Id, Margin, Order, Rect, Sense, Stroke, pos2, vec2,
};
use frato_command::{DocumentState, Language, Message, Text};
use serde_json::Value;

use crate::{
    icons::{self, Icon},
    pointed::{self, Named},
    prompt::Request,
    snapshot::Snapshot,
    texts,
    theme::{self, Theme, size, space, stroke},
    widgets,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    /// Stays until it is closed.
    Error,
    /// The command did its work, but wood is lost if nobody reads this. Stays until it is closed.
    Warning,
    /// Goes by itself once there was time to read it.
    Remark,
}

#[derive(Debug)]
struct Notice {
    level: Level,
    message: Message,
    /// How often the same thing happened.
    count: u32,
    /// Seconds it still has to be seen. Runs only while the window can be read.
    left: f32,
    number: u64,
    /// What a button below it does. Then it stays until somebody answers.
    button: Option<Way>,
    /// More buttons beside it. With them it stays until the caller takes it away.
    others: Vec<Way>,
    /// The drawing and its revision that a question before a command is about. It goes with them.
    about: Option<(u64, u64)>,
    /// The number of what was said, which knows the way on and the parts that are named.
    of: u64,
    /// Remarks omitted from this card but present in the stored text.
    omitted: usize,
}

/// A way on that a message offers.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Way {
    pub label: Text,
    pub request: Request,
}

/// A message that was shown, for whoever wants to read it again.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Said {
    pub level: Level,
    pub message: Message,
    /// How often in a row.
    pub count: u32,
    pub number: u64,
    way: Option<Way>,
    /// The lines to type that it recommends on the screen, in English and in German.
    lines: Vec<[String; 2]>,
    /// The command that said it, counted.
    run: u64,
    /// The states of the drawing in which its way can be gone: the one it was said about, and those after another way of
    /// the same command. See [`DocumentState::state`].
    at: Vec<u64>,
    /// Whether the drawing is in one of them now.
    is_current: bool,
    /// The state after its way was gone.
    done_at: Option<u64>,
    is_done: bool,
    /// What the way changes is in the drawing.
    is_there: bool,
    /// The parts it names, those only that were there at the time, and whether each was missing since. What has the same
    /// number later can be something else.
    named: Vec<(Named, bool)>,
    /// Their timbers that are there now.
    parts: Vec<u64>,
    /// Nobody has looked yet what it names is there.
    is_unread: bool,
}

/// What somebody wants from a message.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Act {
    Run(Request),
    /// Run this line as if somebody had typed it. Only a click does that, never a key.
    Type(String),
    /// Select these timbers and bring them into view.
    Show(Vec<u64>),
    Read(u64),
}

impl Said {
    /// The way on, as long as the drawing is as it was when the message came.
    fn open_way(&self) -> Option<&Way> {
        let is_open = self.is_current && self.is_there;
        self.way.as_ref().filter(|_| is_open)
    }

    /// The recommended lines, as long as the drawing is as it was. What they name can be something else later.
    fn open_lines(&self, language: Language) -> impl Iterator<Item = &String> {
        const MOST: usize = 3;
        let lines = self.lines.iter().filter(|_| self.is_current);
        let lines = lines.map(move |[english, german]| match language {
            Language::English => english,
            Language::German => german,
        });
        lines.take(MOST)
    }

    /// What its button does, the way on before the parts. A recommended line is only for the pointer.
    fn act(&self) -> Option<Act> {
        let way = self.open_way().map(|way| Act::Run(way.request.clone()));
        way.or_else(|| (!self.parts.is_empty()).then(|| Act::Show(self.parts.clone())))
    }

    /// Why a button is not there any more.
    fn end(&self) -> Option<Text> {
        if self.way.is_some() && self.open_way().is_none() {
            return Some(if self.is_done {
                texts::WAY_DONE
            } else {
                texts::WAY_GONE
            });
        }
        let are_gone = !self.named.is_empty() && self.parts.is_empty();
        (are_gone && !self.is_unread).then_some(texts::PARTS_GONE)
    }

    /// Whether its way is this command and can be gone in this state.
    fn leads_to(&self, request: &Request, state: u64) -> bool {
        let way = self.way.as_ref();
        self.at.contains(&state) && way.is_some_and(|way| is_same(&way.request, request))
    }

    fn turn_to(&mut self, state: u64) {
        self.is_current = self.at.contains(&state);
        if self.is_current {
            self.is_done = false;
        } else if self.done_at == Some(state) {
            self.is_done = true;
        }
    }

    /// The buttons below the text, or why they are gone.
    pub fn answers(
        &self,
        ui: &mut egui::Ui,
        (is_listed, keys): (bool, Option<&str>),
        theme: &Theme,
        language: Language,
        left: f32,
    ) -> Option<Act> {
        let way = self.open_way();
        let end = self.end();
        if let Some(end) = end {
            widgets::paragraph(ui, None, end.get(language), theme.ink_quiet, left);
        }
        // Among the messages nobody sees any more what a line was about.
        let mut lines = self.open_lines(language).filter(|_| !is_listed).peekable();
        if way.is_none() && self.parts.is_empty() && lines.peek().is_none() {
            return None;
        }
        let mut wanted = None;
        ui.add_space(space::S);
        for line in lines {
            ui.horizontal(|ui| {
                ui.add_space(left);
                let label = texts::run_line(line, language);
                let button = widgets::text_button(ui, theme, &label, None, false);
                if button.on_hover_text(line).clicked() {
                    wanted = Some(Act::Type(line.clone()));
                }
            });
            ui.add_space(space::S);
        }
        if way.is_none() && self.parts.is_empty() {
            return wanted;
        }
        ui.horizontal_wrapped(|ui| {
            // The lists have none of their own.
            ui.spacing_mut().item_spacing = egui::Vec2::splat(space::S);
            ui.add_space(left);
            if let Some(way) = way {
                let label = way.label.get(language);
                if widgets::text_button(ui, theme, label, keys, !is_listed).clicked() {
                    wanted = Some(Act::Run(way.request.clone()));
                }
            }
            if !self.parts.is_empty() {
                let label = texts::SHOW_PARTS.get(language);
                let keys = keys.filter(|_| way.is_none());
                if widgets::text_button(ui, theme, label, keys, false).clicked() {
                    wanted = Some(Act::Show(self.parts.clone()));
                }
            }
        });
        wanted
    }
}

/// The same command with the same values, where 5300 is 5300.0.
fn is_same(one: &Request, other: &Request) -> bool {
    fn is_value(one: &Value, other: &Value) -> bool {
        match (one, other) {
            (Value::Number(one), Value::Number(other)) => one.as_f64() == other.as_f64(),
            (Value::Array(one), Value::Array(other)) => {
                one.len() == other.len() && one.iter().zip(other).all(|(a, b)| is_value(a, b))
            }
            (Value::Object(one), Value::Object(other)) => {
                let is_in =
                    |(name, a): (&String, &Value)| other.get(name).is_some_and(|b| is_value(a, b));
                one.len() == other.len() && one.iter().all(is_in)
            }
            _ => one == other,
        }
    }
    one.id == other.id && is_value(&one.params, &other.params)
}

/// Messages in a right corner of the viewport, the one far from the command bar.
#[derive(Debug, Default)]
pub(crate) struct Notices {
    list: Vec<Notice>,
    /// Hidden for a while, see [`crate::Ui::set_aside`].
    aside: Vec<Notice>,
    next: u64,
    /// Of the messages on the screen.
    height: f32,
    /// The oldest first.
    said: Vec<Said>,
    /// The state of the drawing that messages are about now, see [`DocumentState::state`].
    now: u64,
    /// Counts the commands that were run.
    run: u64,
    /// Which drawing that is, see [`DocumentState::drawing`].
    drawing: Option<u64>,
    /// The snapshot that the parts were looked up in.
    seen: Option<(u64, u64)>,
}

const SHOWN: usize = 4;
/// What was said long ago helps nobody any more.
const MOST_SAID: usize = 200;
const WIDTH: f32 = 340.0;
/// Whoever wants to go the way on has to find the button first.
const WAY_TIME: f32 = 25.0;
/// Then a message that was answered is off the screen.
const ANSWERED_TIME: f32 = 5.0;

/// A slow reader takes about ten letters a second.
fn reading_time(message: &Message) -> f32 {
    let letters = message.de.chars().count().max(message.en.chars().count());
    let letters = f32::from(u16::try_from(letters).unwrap_or(u16::MAX));
    (3.0 + letters * 0.1).clamp(6.0, 60.0)
}

impl Notices {
    /// Everything that was said, the oldest first.
    pub fn said(&self) -> &[Said] {
        &self.said
    }

    pub fn add(&mut self, level: Level, message: Message) {
        self.add_short(level, message.clone(), message, 0);
    }

    /// Shows a short form of a long message. The whole of it can be read among the messages.
    pub fn add_short(&mut self, level: Level, message: Message, whole: Message, omitted: usize) {
        let message = texts::quoted(&message);
        let full = (omitted > 0).then(|| texts::quoted(&whole));
        // Two cards can show the same first three remarks and yet link to different texts.
        let same = self.list.iter().position(|notice| {
            notice.level == level
                && notice.message == message
                && notice.omitted == omitted
                && full.as_ref().is_none_or(|full| {
                    self.said_in(notice)
                        .is_some_and(|said| &said.message == full)
                })
        });
        let of = self.keep(level, &whole);
        if let Some(said) = self.said.last_mut() {
            said.lines.clone_from(&message.lines);
        }
        let least = if whole.next.is_some() { WAY_TIME } else { 0.0 };
        let left = reading_time(&message).max(least);
        if let Some(same) = same.and_then(|at| self.list.get_mut(at)) {
            same.count += 1;
            same.left = left;
            same.of = of;
            return;
        }
        self.next += 1;
        self.list.push(Notice {
            level,
            message,
            count: 1,
            left,
            number: self.next,
            button: None,
            others: Vec::new(),
            about: None,
            of,
            omitted,
        });
    }

    /// Puts a message among those that can be read again, but not on the screen. Returns its number.
    pub fn keep(&mut self, level: Level, message: &Message) -> u64 {
        let message = texts::quoted(message);
        let way = message.next.as_deref().map(|next| Way {
            label: next.label,
            request: Request {
                id: next.id,
                params: Value::Object(next.params.clone()),
            },
        });
        self.next += 1;
        let mut said = Said {
            level,
            count: 1,
            number: self.next,
            way,
            lines: Vec::new(),
            run: self.run,
            at: vec![self.now],
            is_current: true,
            done_at: None,
            is_done: false,
            is_there: true,
            named: pointed::named(&message.de)
                .into_iter()
                .map(|named| (named, false))
                .collect(),
            parts: Vec::new(),
            is_unread: true,
            message,
        };
        let last = self.said.last();
        if let Some(last) = last.filter(|last| last.message == said.message && last.level == level)
        {
            said.count += last.count;
            for notice in self
                .list
                .iter_mut()
                .filter(|notice| notice.of == last.number)
            {
                notice.of = said.number;
            }
            self.said.pop();
        }
        // A live card may wait behind newer ones without ageing. Keep its full text
        // even if the ordinary log limit is reached while it waits.
        while self.said.len() >= MOST_SAID {
            let oldest = self
                .said
                .iter()
                .position(|said| !self.list.iter().any(|notice| notice.of == said.number));
            let Some(oldest) = oldest else { break };
            self.said.remove(oldest);
        }
        self.said.push(said);
        self.next
    }

    /// A command was run, by a button or by somebody who typed it: from the state `before` to the one of `document`.
    /// What is said from now on is about that one.
    pub fn ran(
        &mut self,
        request: &Request,
        before: u64,
        document: &DocumentState,
        is_accepted: bool,
    ) {
        self.run += 1;
        self.leave_for(document.drawing, true);
        let after = document.state;
        let mut of_runs = Vec::new();
        for said in &mut self.said {
            if !said.leads_to(request, before) {
                continue;
            }
            if after == before {
                // It was refused or had nothing to do, and here it would be the same again.
                said.at.retain(|state| *state != before);
                said.is_done = is_accepted;
            } else {
                said.done_at = Some(after);
                of_runs.push(said.run);
            }
            let mut cards = self.list.iter_mut();
            if let Some(card) = cards.find(|card| card.of == said.number) {
                card.left = ANSWERED_TIME;
            }
        }
        for said in &mut self.said {
            // The other ways of the same command are still to be gone.
            let is_other = of_runs.contains(&said.run) && said.done_at != Some(after);
            if is_other && said.at.contains(&before) {
                said.at.push(after);
            }
        }
        self.turn_to(after);
    }

    fn turn_to(&mut self, state: u64) {
        self.now = state;
        for said in &mut self.said {
            said.turn_to(state);
        }
    }

    /// What was said about another drawing has nothing to do with the numbers in this one. What nobody has looked up
    /// yet can be about the new one already.
    fn leave_for(&mut self, drawing: u64, with_unread: bool) {
        let before = self.drawing.replace(drawing);
        if before.is_none_or(|before| before == drawing) {
            return;
        }
        for said in &mut self.said {
            if said.is_unread && !with_unread {
                continue;
            }
            said.at.clear();
            said.done_at = None;
            said.named.clear();
            said.parts.clear();
        }
    }

    /// Looks up what the messages name in the drawing as it is.
    pub fn look_up(&mut self, snapshot: &Snapshot) {
        self.leave_for(snapshot.document.drawing, false);
        self.turn_to(snapshot.document.state);
        let now = (snapshot.document.drawing, snapshot.document.revision);
        self.list
            .retain(|notice| notice.about.is_none_or(|about| about == now));
        let seen = Some((snapshot.generation, self.now));
        let is_known = self.seen == seen;
        self.seen = seen;
        for said in &mut self.said {
            if is_known && !said.is_unread {
                continue;
            }
            if std::mem::take(&mut said.is_unread) {
                said.named.retain(|(named, _)| named.is_certain(snapshot));
                said.lines.retain(|[english, german]| {
                    pointed::is_to_run(english, snapshot, Language::English)
                        && pointed::is_to_run(german, snapshot, Language::German)
                });
            }
            let mut parts = BTreeSet::new();
            for (named, is_lost) in &mut said.named {
                let elements = named.elements(snapshot);
                *is_lost = elements.is_empty() || *is_lost && !said.is_current;
                if !*is_lost {
                    parts.extend(elements);
                }
            }
            said.parts = parts.into_iter().collect();
            let way = said.way.as_ref();
            said.is_there = way.is_none_or(|way| pointed::is_there(&way.request, snapshot));
        }
    }

    fn said_in(&self, notice: &Notice) -> Option<&Said> {
        self.said.iter().rev().find(|said| said.number == notice.of)
    }

    /// The newest message on the screen that has a button.
    fn front(&self) -> Option<&Notice> {
        let mut shown = self.list.iter().rev().take(SHOWN);
        shown.find(|notice| {
            let said = self.said_in(notice);
            notice.button.is_some() || said.is_some_and(|said| said.act().is_some())
        })
    }

    /// Presses the button of the newest message: one on the screen, or else the last of the list.
    pub fn answer(&mut self) -> Option<Act> {
        let Some(front) = self.front() else {
            let mut said = self.said.iter().rev();
            return said.find_map(|said| said.act());
        };
        if let Some(way) = &front.button {
            let (number, act) = (front.number, Act::Run(way.request.clone()));
            self.list
                .retain(|notice| notice.number != number || !notice.others.is_empty());
            return Some(act);
        }
        self.said_in(front).and_then(|said| said.act())
    }

    /// Takes a message off the screen that was read somewhere else.
    pub fn close(&mut self, message: &Message) {
        let message = texts::quoted(message);
        self.list
            .retain(|notice| notice.message != message || notice.button.is_some());
    }

    /// Takes a question off the screen that was answered in another way than with its button.
    pub fn answered(&mut self, message: &Message) {
        let message = texts::quoted(message);
        self.list.retain(|notice| notice.message != message);
        self.aside.retain(|notice| notice.message != message);
    }

    pub fn set_aside(&mut self, message: &Message, is_aside: bool) {
        let message = texts::quoted(message);
        let (from, to) = if is_aside {
            (&mut self.list, &mut self.aside)
        } else {
            (&mut self.aside, &mut self.list)
        };
        to.extend(from.extract_if(.., |notice| notice.message == message));
        // What comes back takes its old place: a newer question keeps the key.
        to.sort_by_key(|notice| notice.number);
    }

    /// A step was taken back. What was only said about it is not so any more; it can still be read among the messages.
    /// A message with a way on says itself whether that is open.
    pub fn take_back(&mut self) {
        let (said, now) = (&self.said, self.now);
        let is_undone = |notice: &Notice| {
            let said = said.iter().rev().find(|said| said.number == notice.of);
            said.is_some_and(|said| said.way.is_none() && said.at.iter().all(|state| *state > now))
        };
        self.list.retain(|notice| {
            notice.level == Level::Error || notice.button.is_some() || !is_undone(notice)
        });
    }

    /// A remark with a button.
    pub fn ask(&mut self, message: Message, way: Way) {
        // Asked again it stands last, and the button is that of the last one.
        self.answered(&message);
        self.add(Level::Remark, message);
        if let Some(notice) = self.list.last_mut() {
            notice.button = Some(way);
        }
    }

    /// A remark with several buttons, see [`crate::Ui::ask_among`].
    pub fn ask_among(&mut self, message: Message, ways: Vec<Way>) {
        let mut ways = ways.into_iter();
        let Some(first) = ways.next() else {
            return self.add(Level::Remark, message);
        };
        self.ask(message, first);
        if let Some(notice) = self.list.last_mut() {
            notice.others = ways.collect();
        }
    }

    /// Another text for a message on the screen. The list of what was said keeps the first one.
    pub fn reword(&mut self, message: &Message, to: &Message) {
        let message = texts::quoted(message);
        for notice in (self.list.iter_mut()).filter(|notice| notice.message == message) {
            notice.message = texts::quoted(to);
        }
    }

    /// The question before a command. There is only one at a time, and only as long as the drawing and what is chosen in
    /// it stay as they are.
    pub fn ask_before(&mut self, question: Message, way: Way, document: &DocumentState) {
        self.list.retain(|notice| notice.about.is_none());
        self.ask(question, way);
        if let Some(notice) = self.list.last_mut() {
            notice.about = Some((document.drawing, document.revision));
        }
    }

    /// The command runs, so nobody has to be asked about it any more, also if it was typed with other values.
    pub fn went(&mut self, id: &str) {
        self.list.retain(|notice| {
            let way = notice.button.as_ref().filter(|_| notice.about.is_some());
            way.is_none_or(|way| way.request.id != id)
        });
    }

    /// Lets time pass. Nothing ages while the pointer rests on a message, while the window is in the
    /// background, or while more messages wait than fit.
    pub fn pass(&mut self, seconds: f32, reading: bool) {
        if reading {
            for notice in self.list.iter_mut().rev().take(SHOWN) {
                if notice.level == Level::Remark && notice.button.is_none() {
                    notice.left -= seconds;
                }
            }
        }
        self.list.retain(|notice| notice.left > 0.0);
    }

    /// Takes all off the screen at once, but no question: nobody could answer it later. What the others said can still be
    /// read among the messages.
    pub fn close_all(&mut self) {
        self.list.retain(|notice| notice.button.is_some());
    }

    pub fn is_shown(&self) -> bool {
        !self.list.is_empty()
    }

    /// How many [`Self::close_all`] takes away.
    pub fn can_close(&self) -> usize {
        let all = self.list.iter();
        all.filter(|notice| notice.button.is_none()).count()
    }

    pub fn show(
        &mut self,
        ctx: &Context,
        mut area: Rect,
        (at_top, keys, messages): (bool, Option<&str>, Option<&str>),
        theme: &Theme,
        language: Language,
    ) -> Option<Act> {
        if self.list.is_empty() {
            return None;
        }
        // In a low viewport the messages need the room more.
        if area.height() >= size::SIGNS * 4.0 {
            area.min.y += size::SIGNS - space::L;
        }
        let mut closed = None;
        let mut are_closed = false;
        let mut wanted = None;
        let front = self.front().map(|notice| notice.number);
        let width = WIDTH.min(area.width() - 2.0 * space::L);
        if width < 120.0 {
            return None;
        }
        let hidden = self.list.len().saturating_sub(SHOWN);
        // From the left edge, because egui reckons the place of a right one from the width of the last frame. With a
        // scroll bar that depends on the place by a hair, and the messages jumped to and fro by a pixel.
        let left = area.right() - space::L - width;
        let (corner, pivot) = if at_top {
            (pos2(left, area.top() + space::L), Align2::LEFT_TOP)
        } else {
            (pos2(left, area.bottom() - space::L), Align2::LEFT_BOTTOM)
        };
        let response = Area::new(id())
            .order(Order::Foreground)
            .pivot(pivot)
            .fixed_pos(corner)
            .constrain_to(area)
            .show(ctx, |ui| {
                ui.set_width(width);
                let height = area.height() - 2.0 * space::L;
                let mut messages = |ui: &mut egui::Ui| {
                    ui.spacing_mut().item_spacing.y = space::S + 2.0;
                    for (index, notice) in self.list.iter().rev().take(SHOWN).enumerate() {
                        let are_more = index == 0 && self.can_close() > 1;
                        let keys = keys.filter(|_| front == Some(notice.number));
                        let said = self.said_in(notice);
                        match card(
                            ui,
                            (notice, said),
                            (keys, are_more, messages),
                            theme,
                            language,
                        ) {
                            Answer::None => {}
                            Answer::Closed => closed = Some(notice.number),
                            Answer::AllClosed => are_closed = true,
                            Answer::Taken(request) => {
                                closed = Some(notice.number);
                                wanted = Some(Act::Run(request));
                            }
                            Answer::Wanted(act) => wanted = Some(act),
                        }
                    }
                    if hidden > 0 {
                        Frame::new()
                            .fill(theme.ground)
                            .corner_radius(CornerRadius::same(size::CORNER))
                            .inner_margin(Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                if let Some(notice) = self.list.iter().rev().nth(SHOWN) {
                                    wanted =
                                        read_link(ui, hidden, notice.of, messages, theme, language)
                                            .or(wanted.take());
                                }
                            });
                    }
                };
                // Many long messages in a small window scroll instead of growing over the bar.
                egui::ScrollArea::vertical()
                    .id_salt("notices")
                    .max_height(height)
                    .min_scrolled_height(height)
                    .show(ui, |ui| messages(ui));
            })
            .response;
        // At the lower edge the messages move up as they grow, which shows only when they are drawn
        // again.
        if (self.height - response.rect.height()).abs() > 0.5 {
            self.height = response.rect.height();
            ctx.request_discard("the messages need another size");
            ctx.request_repaint();
        }
        if are_closed {
            self.close_all();
            ctx.request_repaint();
        }
        if let Some(number) = closed {
            self.list.retain(|notice| notice.number != number);
        }
        let seconds = ctx.input(|input| input.stable_dt.min(0.5));
        let focused = ctx.input(|input| input.viewport().focused.unwrap_or(true));
        let reading = focused && !response.contains_pointer();
        self.pass(seconds, reading);
        if self.list.iter().any(|notice| notice.level == Level::Remark) {
            ctx.request_repaint_after_secs(0.25);
        }
        wanted
    }
}

/// Where the messages lie.
pub(crate) fn id() -> Id {
    Id::unique("frato notices")
}

/// What somebody did with a message.
enum Answer {
    None,
    Closed,
    /// This one and all others.
    AllClosed,
    /// The button of a question, which is answered with that.
    Taken(Request),
    /// Another button. The message stays and says what became of it.
    Wanted(Act),
}

fn read_link(
    ui: &mut egui::Ui,
    count: usize,
    number: u64,
    keys: Option<&str>,
    theme: &Theme,
    language: Language,
) -> Option<Act> {
    let more = texts::more_messages(count, language);
    let label = texts::ALL_NOTICES.get(language);
    let words = match keys {
        Some(keys) => format!("{more} · {label} ({keys})"),
        None => format!("{more} · {label}"),
    };
    widgets::link(ui, &words, (&words, label), size::ROW, theme).then_some(Act::Read(number))
}

fn card(
    ui: &mut egui::Ui,
    (notice, said): (&Notice, Option<&Said>),
    (keys, are_more, messages): (Option<&str>, bool, Option<&str>),
    theme: &Theme,
    language: Language,
) -> Answer {
    let (icon, title, color, fill) = match notice.level {
        Level::Error => (Icon::Error, texts::ERROR, theme.error, theme.error_ground),
        Level::Warning => (Icon::Error, texts::WARNING, theme.error, theme.error_ground),
        Level::Remark => (Icon::Remark, texts::REMARK, theme.ink, theme.raised),
    };
    let mut answer = Answer::None;
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(
            stroke::LINE,
            if notice.level == Level::Remark {
                theme.outline
            } else {
                theme.error
            },
        ))
        .corner_radius(CornerRadius::same(size::CORNER))
        .inner_margin(Margin {
            left: 10,
            right: 4,
            top: 6,
            bottom: 9,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(16.0, 24.0), Sense::hover());
                icons::paint(ui.painter(), rect, icon, color);
                let title = title.get(language);
                let title = if notice.count > 1 {
                    format!("{title} ×{}", notice.count)
                } else {
                    title.to_owned()
                };
                ui.label(
                    egui::RichText::new(title)
                        .font(theme::strong(theme::text::BODY))
                        .color(color),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = texts::CLOSE.get(language);
                    if widgets::icon_button(ui, theme, Icon::Close, label, 24.0).clicked() {
                        answer = Answer::Closed;
                    }
                    let label = texts::CLOSE_ALL.get(language);
                    if are_more && widgets::text_button(ui, theme, label, None, false).clicked() {
                        answer = Answer::AllClosed;
                    }
                });
            });
            widgets::paragraph(ui, None, notice.message.get(language), theme.ink, 24.0);
            if notice.omitted > 0
                && let Some(act) =
                    read_link(ui, notice.omitted, notice.of, messages, theme, language)
            {
                answer = Answer::Wanted(act);
            }
            if let Some(way) = &notice.button {
                ui.add_space(space::S);
                // A second line of buttons begins below the first one, not below the sign.
                let beside = Margin {
                    left: 24,
                    ..Margin::ZERO
                };
                Frame::new().inner_margin(beside).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::splat(space::S);
                        let label = way.label.get(language);
                        if widgets::text_button(ui, theme, label, keys, true).clicked() {
                            let request = way.request.clone();
                            answer = if notice.others.is_empty() {
                                Answer::Taken(request)
                            } else {
                                Answer::Wanted(Act::Run(request))
                            };
                        }
                        for way in &notice.others {
                            let label = way.label.get(language);
                            if widgets::text_button(ui, theme, label, None, false).clicked() {
                                answer = Answer::Wanted(Act::Run(way.request.clone()));
                            }
                        }
                    });
                });
            } else if let Some(said) = said
                && let Some(act) = said.answers(ui, (false, keys), theme, language, 24.0)
            {
                answer = Answer::Wanted(act);
            }
        });
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_live_card_keeps_its_full_text_past_the_log_limit() {
        let mut notices = Notices::default();
        let full = Message::new("Fourth remark", "Vierter Hinweis");
        notices.add_short(
            Level::Remark,
            Message::new("Short", "Kurz"),
            full.clone(),
            1,
        );
        for number in 0..=MOST_SAID {
            let line = format!("New entry {number}");
            notices.keep(Level::Remark, &Message::new(&line, &line));
        }
        let card = notices.list.first().unwrap();
        assert_eq!(notices.said_in(card).map(|said| &said.message), Some(&full));
        assert_eq!(notices.said.len(), MOST_SAID);
    }

    #[test]
    fn remarks_wait_until_they_could_be_read() {
        let mut notices = Notices::default();
        let long = "Die Verbindung hat ihr Gegenstück verloren. ".repeat(4);
        notices.add(Level::Remark, Message::new("r", long));
        notices.pass(10.0, true);
        assert_eq!(
            notices.list.len(),
            1,
            "long texts need more than ten seconds"
        );
        notices.pass(1000.0, false);
        assert_eq!(notices.list.len(), 1, "nobody could read it");
        notices.pass(60.0, true);
        assert!(notices.list.is_empty());
    }
}
