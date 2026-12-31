//! Writing on the plan itself: the text of a new thing where it was clicked, and that of one that is there.

use egui::{
    Color32, Event, FontFamily, FontId, Key, KeyboardShortcut, Modifiers, Pos2, Rect, StrokeKind,
    TextEdit, Ui, UiBuilder, vec2,
};
use frato_command::{DrawnSheet, Language, Text};
use serde_json::{Value, json};

use super::dimension::Asked;
use super::hit::{Box2, outwards};
use super::tools_own::sheet_view;
use super::{Act, Board, Paper, Place, single};
use crate::input::vector;
use crate::prompt::Request;
use crate::theme::{self, Theme, stroke};
use crate::widgets;

const HINT: Text = Text::new("Text, Enter ends", "Text, Enter beendet");
/// Letters are never smaller than this while somebody writes them, in points of the screen.
const LEAST: f32 = 12.0;
/// How large the letters of a face are for one unit of the height of its capitals.
const BY_CAPITAL: f32 = 1.43;
/// The height of the letters of a new text, in mm.
const USUAL: f64 = 2.0;

/// A text that somebody writes just now.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Writing {
    /// The key of the text or note that is changed. None for a new one.
    of: Option<String>,
    /// The left end of its first line, or its upper left corner if it is there already.
    at: Place,
    height: f64,
    text: String,
    before: String,
    /// A sign can do without its text.
    can_go: bool,
    /// It has had the keyboard.
    is_open: bool,
}

impl Board {
    /// The running command asks for the text of what was clicked. `start` is what was typed before and refused.
    pub(super) fn write(&mut self, asked: &Asked, start: &str) {
        if self.writing.as_ref().is_some_and(|own| own.of.is_none()) {
            return;
        }
        let place = ["through", "at"]
            .iter()
            .find_map(|name| asked.params.get(name));
        let world = place.and_then(vector);
        let sheet = self.state.sheet.as_ref();
        let (Some(world), Some(sheet), Some(view)) = (world, sheet, self.asking.view()) else {
            return;
        };
        let own = sheet.views.iter().find(|own| own.key == view).cloned();
        let view = own.unwrap_or_else(|| sheet_view(sheet));
        let height = asked.params.get("height").and_then(Value::as_f64);
        self.writing = Some(Writing {
            of: None,
            at: view.to_paper(world.to_array()),
            height: height.unwrap_or(USUAL),
            text: start.replace("\\n", "\n"),
            before: String::new(),
            can_go: false,
            is_open: false,
        });
    }

    /// Nobody asks for the text of a new thing any more.
    pub(super) fn end_new_text(&mut self) {
        self.writing.take_if(|own| own.of.is_none());
    }

    /// Lets somebody change the text that is chosen, as soon as it is known.
    pub(super) fn change_text(&mut self, key: String) {
        self.choose(vec![key.clone()]);
        self.to_change = Some(key);
    }

    /// The key of the text or note that somebody wrote at a place.
    pub(super) fn written_at(&self, sheet: &DrawnSheet, paper: Paper, at: Pos2) -> Option<String> {
        let hit = self.hit(sheet, paper, at)?;
        let mut ways = outwards(&sheet.things, hit).filter_map(|at| sheet.things.get(at));
        let own = ways.find(|thing| Self::is_own(&thing.key))?;
        let index = sheet.things.iter().position(|thing| thing.key == own.key);
        let index = index.and_then(|index| u32::try_from(index).ok());
        let has_text = sheet.texts.iter().any(|text| text.thing == index);
        // A dimension has a text as well, but nobody types that.
        (has_text && own.is_written).then(|| own.key.clone())
    }

    /// Opens the text that is to be changed.
    fn open_text(&mut self) {
        let Some(key) = self.to_change.take() else {
            return;
        };
        let row = self.about.rows.first().filter(|row| row.key == key);
        let Some(row) = row else {
            // Nothing is known yet while a new picture is worked out, and after a double click on what was not chosen.
            let is_known = !self.state.is_working && self.about.is_of(&self.meant());
            self.to_change = (!is_known).then_some(key);
            return;
        };
        let can_go = row.is_free_fastener();
        let text = row.values.get("text").and_then(Value::as_str);
        let text = text.or(can_go.then_some(""));
        let (Some(text), Some(thing)) = (text, self.chosen_things().next()) else {
            return;
        };
        let room = Box2::of(thing);
        let height = row.values.pointer("/letters/height");
        self.writing = Some(Writing {
            at: match (row.is("note"), row.points.get(1)) {
                (true, Some(at)) => *at,
                _ => [room.low[0], room.high[1]],
            },
            height: height.and_then(Value::as_f64).unwrap_or(USUAL),
            text: text.to_owned(),
            before: text.to_owned(),
            can_go,
            is_open: false,
            of: Some(key),
        });
    }

    /// The field over the paper in which somebody writes.
    pub(super) fn field(
        &mut self,
        ui: &mut Ui,
        paper: Paper,
        whole: Rect,
        language: Language,
        acts: &mut Vec<Act>,
    ) {
        self.open_text();
        if self.to_change.is_some() {
            // Nobody has to move the mouse for it to open.
            ui.request_repaint_after_secs(0.05);
        }
        let Some(mut writing) = self.writing.take() else {
            return;
        };
        let id = ui.scope_id().with("text on the plan");
        let size = (single(writing.height) * BY_CAPITAL * paper.zoom).max(LEAST);
        let font = FontId::new(size, FontFamily::Name(theme::SHEET.into()));
        let shown = if writing.text.is_empty() {
            HINT.get(language)
        } else {
            &writing.text
        };
        // One more letter always has room.
        let galley =
            (ui.painter()).layout_no_wrap(format!("{shown}W"), font.clone(), Color32::BLACK);
        let rows = writing.text.split('\n').count().max(1);
        let rows = f32::from(u16::try_from(rows).unwrap_or(u16::MAX));
        let line = ui.ctx().fonts_mut(|fonts| fonts.row_height(&font));
        let room = vec2(galley.size().x + 16.0, rows * line + 8.0);
        let corner =
            paper.at(writing.at) - vec2(6.0, if writing.of.is_none() { line } else { 4.0 });
        let mut room = Rect::from_min_size(corner, room);
        // What begins near the right edge is still to be read.
        let over = (room.right() - whole.right()).max(0.0);
        room = room.translate(vec2(-over.min((room.left() - whole.left()).max(0.0)), 0.0));
        let mark = Theme::LIGHT.selection_mark;
        let painter = ui.painter();
        painter.rect_filled(room, widgets::CORNER, Color32::WHITE);
        let edge = egui::Stroke::new(stroke::FOCUS, mark);
        painter.rect_stroke(room, widgets::CORNER, edge, StrokeKind::Outside);

        let has_keys = ui.memory(|memory| memory.has_focus(id));
        let is_enter = |event: &Event| match event {
            Event::Key {
                key: Key::Enter,
                pressed: true,
                modifiers,
                ..
            } => !modifiers.shift,
            _ => false,
        };
        // Whoever holds Shift gets a new line, and Enter alone is the end.
        let is_ended = has_keys
            && ui.input_mut(|input| {
                let count = input.events.len();
                input.events.retain(|event| !is_enter(event));
                count != input.events.len()
            });
        let mut within = ui.new_child(UiBuilder::new().max_rect(room.shrink2(vec2(6.0, 4.0))));
        let edit = TextEdit::multiline(&mut writing.text)
            .id(id)
            .font(font)
            .text_color(Color32::BLACK)
            .hint_text(egui::RichText::new(HINT.get(language)).color(Color32::GRAY))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_rows(1)
            .desired_width(f32::INFINITY)
            .char_limit(4000)
            .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter));
        let response = within.add(edit);
        if !writing.is_open {
            response.request_focus();
            writing.is_open = true;
            self.writing = Some(writing);
            ui.request_repaint();
            return;
        }
        // Whoever looks something up in another window goes on writing after it: the response says there that it has no
        // keyboard, because its window has none.
        let is_left = !is_ended && !ui.memory(|memory| memory.has_focus(id));
        if !is_ended && !is_left {
            self.writing = Some(writing);
            return;
        }
        if is_ended {
            ui.memory_mut(|memory| memory.surrender_focus(id));
        }
        let is_given_up = is_left && ui.input(|input| input.key_pressed(Key::Escape));
        let text = writing.text.trim_end();
        let is_new_text =
            !is_given_up && text != writing.before && (writing.can_go || !text.trim().is_empty());
        match writing.of {
            None if is_new_text => acts.push(Act::Text(text.to_owned())),
            None => acts.push(Act::Leave),
            Some(key) if is_new_text => acts.push(Act::Run(Request {
                id: "drawing.set",
                params: json!({ "drawing": self.open, "things": [key], "text": text }),
            })),
            Some(_) => {}
        }
    }
}
