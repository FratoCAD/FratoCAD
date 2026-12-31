//! The tools of a plan for its views: one more view, a section along a line that somebody draws, a detail or a piece
//! inside a rectangle, and the handles on the edges of the view that is chosen.
//!
//! Nothing is worked out here but where somebody points. The commands get points of the model.

use egui::{
    Align2, CursorIcon, Painter, PointerButton, Popup, Pos2, Rect, Response, Role, Sense,
    SetOpenCommand, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use frato_command::{CommandHost, DrawnSheet, DrawnView, Language, Text};
use serde_json::{Value, json};

use super::hit::Box2;
use super::{
    Act, Around, Board, Freedom, Hand, Paper, Place, REACH, REACH_OF_POINTS, points, sign,
};
use crate::prompt::Request;
use crate::theme::{self, Theme, size, space, stroke};
use crate::{view_tabs, widgets};

const ADD: Text = Text::new("+ View", "+ Ansicht");
const SECTION: Text = Text::new("Section", "Schnitt");
const DETAIL: Text = Text::new("Detail", "Detail");
const ROUND: Text = Text::new("Round detail", "Rundes Detail");
const PIECE: Text = Text::new("Piece", "Ausschnitt");
const ARRANGE: Text = Text::new("Arrange anew", "Neu anordnen");
/// Dimension ground plans, elevations and sections in one go.
const MEASURE: Text = Text::new("Dimension", "Bemaßen");
const ONLY_SIDES: Text = Text::new(
    "Choose a ground plan, an elevation or an upright section.",
    "Wähle einen Grundriss, eine Ansicht von der Seite oder einen senkrechten Schnitt.",
);
const SAVED: Text = Text::new("Saved: ", "Gemerkt: ");
const OF_CHOSEN: Text = Text::new("Of the selected parts only", "Nur von den gewählten Teilen");
/// Most saved views in the menu. The others can be typed.
const MOST_SAVED: usize = 10;
const TOOLS: Text = Text::new("Views of the plan", "Ansichten des Plans");
const SIDES: [(&str, Text); 6] = [
    ("front", Text::new("From the front", "Von vorn")),
    ("back", Text::new("From the back", "Von hinten")),
    ("left", Text::new("From the left", "Von links")),
    ("right", Text::new("From the right", "Von rechts")),
    ("top", Text::new("From above", "Von oben")),
    ("isometric", Text::new("Isometric", "Isometrie")),
];
const DRAW_LINE: Text = Text::new(
    "Draw the line of the section in a view, from its beginning to its end. With Alt it can slant. Esc ends it.",
    "Zieh in einer Ansicht die Schnittlinie vom Anfang bis zum Ende. Mit Alt darf sie schräg sein. Esc beendet.",
);
const SAY_SIDE: Text = Text::new(
    "Click on the side of the line that the section is to show. Esc ends it.",
    "Klick auf die Seite der Linie, die der Schnitt zeigen soll. Esc beendet.",
);
const DRAW_DETAIL: Text = Text::new(
    "Draw a rectangle around the place that is to be shown larger. Esc ends it.",
    "Zieh ein Rechteck um die Stelle, die größer gezeigt werden soll. Esc beendet.",
);
const DRAW_PIECE: Text = Text::new(
    "Draw a rectangle around what is to be left of the view. Esc ends it.",
    "Zieh ein Rechteck um das, was von der Ansicht übrig bleiben soll. Esc beendet.",
);
const IN_VIEW: Text = Text::new(
    "Begin in a view of the plan; an isometric one does not do.",
    "Fang in einer Ansicht des Plans an; eine Isometrie geht dafür nicht.",
);
const TOO_NEAR: Text = Text::new(
    "That is too near to the beginning.",
    "Das ist zu nah am Anfang.",
);

/// Half the side of the square on an edge that can be pulled, and how near to it is on it.
const HANDLE: f32 = 3.5;
const ON_HANDLE: f32 = 7.0;
/// The tools take at most this part of the row. Without the room only the menu is left, which has all of them.
const SHARE: f32 = 0.65;
/// So much beyond its parts a view gets on the sides that nobody pulled, in mm of the paper. An edge of a part that lies
/// on the edge of a piece is not drawn.
const BEYOND: f64 = 1.0;
/// A view that is in line with others leaves the line when it is pulled farther than this, in points of the screen.
const TEAR: f32 = 28.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Section,
    Detail { is_round: bool },
    Piece,
}

/// What a word in the row above the paper does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Press {
    Take(Kind),
    /// Asks for this command at once, for the whole plan.
    Ask(&'static str),
}

/// Whether a view can get its dimensions in one go: a ground plan, a side view or an upright section.
fn is_measured_in_one(view: &DrawnView) -> bool {
    let is_upright = view.up.last().is_some_and(|up| *up > 1.0 - 1e-6);
    let ground = view.key.rsplit('/').next() == Some("ground");
    (is_upright || ground) && !view.shows.is_part && !view.shows.is_detail
}

/// What somebody draws just now.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Tool {
    kind: Kind,
    /// The key of the view in which it was begun.
    view: String,
    points: Vec<Place>,
    /// The last click could not be used: where it was, and why.
    unusable: Option<(Place, Text)>,
}

/// Which edges of a view are pulled: -1 for the left or the lower one, 1 for the others, 0 for none.
pub(super) type Side = [i8; 2];

const HANDLES: [Side; 8] = [
    [-1, -1],
    [0, -1],
    [1, -1],
    [-1, 0],
    [1, 0],
    [-1, 1],
    [0, 1],
    [1, 1],
];

fn middle([ax, ay]: Place, [bx, by]: Place) -> Place {
    [ax.midpoint(bx), ay.midpoint(by)]
}

fn way([ax, ay]: Place, [bx, by]: Place) -> Place {
    [bx - ax, by - ay]
}

/// Whether a place lies to the left of the line, as one goes along it.
fn is_left(line: [Place; 2], at: Place) -> bool {
    let [from, to] = line;
    let ([along, up], [right, high]) = (way(from, to), way(from, at));
    along * high - up * right >= 0.0
}

impl Board {
    // ---- the row above the paper ----

    /// Draws the tools at the right end of the row and returns how wide they are.
    pub(super) fn tools(
        &mut self,
        ui: &mut Ui,
        whole: Rect,
        host: &dyn CommandHost,
        around: Around<'_>,
        acts: &mut Vec<Act>,
    ) -> f32 {
        let Around { theme, language } = around;
        let row = Rect::from_min_size(whole.min, vec2(whole.width(), size::ROW));
        let painter = ui.painter_at(whole);
        painter.rect_filled(row, 0, theme.panel);
        painter.hline(row.x_range(), row.bottom(), Stroke::new(1.0, theme.line));
        let tools = [
            (SECTION, Press::Take(Kind::Section)),
            (DETAIL, Press::Take(Kind::Detail { is_round: false })),
            (PIECE, Press::Take(Kind::Piece)),
            (ARRANGE, Press::Ask("drawing.arrange")),
            (MEASURE, Press::Ask("drawing.measure")),
        ];
        // The views of a part are given.
        let is_of_part = self.is_of_part();
        let mut tools = tools.get(if is_of_part { 3..4 } else { 0..5 });
        let wide = |label: &Text| {
            let label = label.get(language);
            let words = widgets::cut_text(&painter, label, theme::body(), theme.ink, f32::INFINITY);
            words.size().x + 2.0 * space::M
        };
        let menu = if is_of_part { 0.0 } else { wide(&ADD) };
        let all = |tools: &[(Text, Press)]| tools.iter().map(|(label, _)| wide(label)).sum::<f32>();
        // In a narrow window the last one goes first. The menu has it as well.
        if let Some([others @ .., (MEASURE, _)]) = tools
            && (!self.has_sides() || menu + tools.map_or(0.0, all) > row.width() * SHARE)
        {
            tools = Some(others);
        }
        let tools = tools.unwrap_or_default();
        let others = all(tools);
        let has_room = is_of_part || menu + others <= row.width() * SHARE;
        let whole_width = if has_room { menu + others } else { menu } + space::S;
        let mut left = row.right() - whole_width;
        let mut place = |label: &Text| {
            let from = pos2(left, row.top());
            left += wide(label);
            Rect::from_min_max(from, pos2(left, row.bottom() - 1.0))
        };
        if !is_of_part {
            let adds = word(ui, place(&ADD), ADD.get(language), false, theme);
            self.menu(&adds, host, around, acts);
        }
        for (label, press) in tools.iter().filter(|_| has_room) {
            let mut tool = self.tool.iter();
            let is_on = tool.any(|tool| Press::Take(tool.kind) == *press);
            if word(ui, place(label), label.get(language), is_on, theme).clicked() {
                self.press(*press, acts);
            }
        }
        whole_width
    }

    fn menu(
        &mut self,
        button: &Response,
        host: &dyn CommandHost,
        around: Around<'_>,
        acts: &mut Vec<Act>,
    ) {
        let Around { theme, language } = around;
        let name = TOOLS.get(language);
        button.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        Popup::menu(button).show(|ui| {
            ui.set_width(230.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            if host.elements().iter().any(|part| part.selected) {
                let label = OF_CHOSEN.get(language);
                ui.horizontal(|ui| {
                    ui.set_min_height(size::BUTTON);
                    ui.add_space(space::M);
                    let is_on = self.is_of_chosen;
                    if widgets::switch(ui, theme, label, is_on, language).clicked() {
                        self.is_of_chosen = !is_on;
                    }
                    ui.label(label);
                });
            } else {
                self.is_of_chosen = false;
            }
            let mut entry = |label: &Text| {
                let is_clicked = view_tabs::entry(ui, label.get(language), None, theme);
                if is_clicked {
                    ui.close();
                }
                is_clicked
            };
            for (side, label) in &SIDES {
                if entry(label) {
                    let mut params = json!({ "view": side });
                    if let Some(params) = params.as_object_mut().filter(|_| self.is_of_chosen) {
                        params.insert("selected".to_owned(), json!(true));
                    }
                    acts.extend(self.asks("drawing.view_add", params));
                }
            }
            for (label, press) in [
                (SECTION, Press::Take(Kind::Section)),
                (DETAIL, Press::Take(Kind::Detail { is_round: false })),
                (ROUND, Press::Take(Kind::Detail { is_round: true })),
                (PIECE, Press::Take(Kind::Piece)),
                (ARRANGE, Press::Ask("drawing.arrange")),
                (MEASURE, Press::Ask("drawing.measure")),
            ] {
                let is_there = label != MEASURE || self.has_sides();
                if is_there && entry(&label) {
                    self.press(press, acts);
                }
            }
            for saved in host.saved_views().iter().take(MOST_SAVED) {
                let label = format!("{}{}", SAVED.get(language), saved.name);
                if view_tabs::entry(ui, &label, None, theme) {
                    let params = json!({ "view": "saved", "saved": saved.name });
                    acts.extend(self.asks("drawing.view_add", params));
                    ui.close();
                }
            }
        });
    }

    fn has_sides(&self) -> bool {
        let sheet = self.sheet();
        sheet.is_some_and(|sheet| sheet.views.iter().any(is_measured_in_one))
    }

    /// What a right click on a view offers.
    pub(super) fn menu_of_view(
        &mut self,
        (sheet, paper): (&DrawnSheet, Paper),
        response: &Response,
        around: Around<'_>,
        acts: &mut Vec<Act>,
    ) {
        let Around { theme, language } = around;
        let is_free = self.tool.is_none() && !self.takes_points() && !self.is_of_part();
        let clicked = response.secondary_clicked() && is_free;
        let at = response.interact_pointer_pos().filter(|_| clicked);
        let view = at.and_then(|at| points::view_at(sheet, paper.back(at)));
        if let Some(view) = view {
            self.menu_at = Some(view.key.clone());
        }
        let opens = view.map(|_| SetOpenCommand::Bool(true));
        let mut views = sheet.views.iter();
        let view = views.find(|view| self.menu_at.as_ref() == Some(&view.key));
        let Some(view) = view else {
            return;
        };
        Popup::context_menu(response).open_memory(opens).show(|ui| {
            ui.set_width(230.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let why = (!is_measured_in_one(view)).then(|| ONLY_SIDES.get(language));
            if view_tabs::entry(ui, MEASURE.get(language), why, theme) {
                acts.extend(self.asks("drawing.measure", json!({ "view": view.key })));
                ui.close();
            }
        });
    }

    /// Takes a tool, or puts it away if it is in the hand already. What asks for something at once puts it away too.
    fn press(&mut self, press: Press, acts: &mut Vec<Act>) {
        let old = self.tool.take();
        let kind = match press {
            Press::Take(kind) => kind,
            Press::Ask(id) => {
                acts.extend(self.asks(id, json!({})));
                return;
            }
        };
        self.choose_nothing();
        self.tool = old.is_none_or(|old| old.kind != kind).then(|| Tool {
            kind,
            view: String::new(),
            points: Vec::new(),
            unusable: None,
        });
    }

    /// A command for the plan that is open.
    pub(super) fn asks(&self, id: &'static str, mut params: Value) -> Option<Act> {
        params
            .as_object_mut()?
            .insert("drawing".to_owned(), json!(self.open?));
        Some(Act::Run(Request { id, params }))
    }

    /// What the next click is for.
    pub fn tool_hint(&self) -> Option<Text> {
        let tool = self.tool.as_ref()?;
        Some(match tool.kind {
            Kind::Section if tool.points.len() > 1 => SAY_SIDE,
            Kind::Section => DRAW_LINE,
            Kind::Detail { .. } => DRAW_DETAIL,
            Kind::Piece => DRAW_PIECE,
        })
    }

    // ---- drawing with a tool ----

    /// The place that is meant by a place of the screen: the nearest point of the parts, and for the end of a section
    /// one that is level with its beginning or plumb over it.
    fn aimed(&self, ui: &Ui, sheet: &DrawnSheet, paper: Paper, at: Pos2) -> Aimed {
        let place = paper.back(at);
        if ui.input(|input| input.modifiers.alt) {
            return Aimed { place, sign: None };
        }
        let point = points::nearest(sheet, place, paper.length(REACH_OF_POINTS));
        let mut own = point.at;
        if let Some(Tool { kind, points, .. }) = &self.tool
            && let (Kind::Section, [from]) = (kind, points.as_slice())
        {
            let ([right, up], [x, y]) = (way(*from, own), *from);
            own = if right.abs() >= up.abs() {
                [own[0], y]
            } else {
                [x, own[1]]
            };
        }
        let sign = point.kind.map(|kind| (kind, point.at));
        Aimed { place: own, sign }
    }

    /// Both ways work: pulling from one point to the other, and a click on each.
    pub(super) fn use_tool(
        &mut self,
        ui: &Ui,
        sheet: &DrawnSheet,
        paper: Paper,
        response: &Response,
        acts: &mut Vec<Act>,
    ) {
        ui.set_cursor_icon(CursorIcon::Crosshair);
        let primary = PointerButton::Primary;
        let is_begun = |own: &Self| own.tool.as_ref().is_some_and(|own| !own.points.is_empty());
        let mut at = None;
        if response.drag_started_by(primary) && !is_begun(self) {
            at = ui.input(|input| input.pointer.press_origin());
        } else if response.clicked_by(primary)
            || response.drag_stopped_by(primary) && is_begun(self)
        {
            at = response.interact_pointer_pos();
        }
        if let Some(at) = at {
            acts.extend(self.put_point(ui, sheet, paper, at));
        }
    }

    fn put_point(&mut self, ui: &Ui, sheet: &DrawnSheet, paper: Paper, at: Pos2) -> Option<Act> {
        let place = self.aimed(ui, sheet, paper, at).place;
        let tool = self.tool.as_mut()?;
        tool.unusable = None;
        match tool.points.as_slice() {
            [] => {
                let Some(view) = points::view_to_draw_in(sheet, place) else {
                    tool.unusable = Some((paper.back(at), IN_VIEW));
                    return Some(Act::Say(IN_VIEW.into()));
                };
                tool.view.clone_from(&view.key);
                tool.points.push(place);
                None
            }
            [from] => {
                let [right, up] = way(*from, place).map(f64::abs);
                let is_line = tool.kind == Kind::Section;
                let length = if is_line {
                    right.hypot(up)
                } else {
                    right.min(up)
                };
                // The same place once more is no line and no rectangle.
                if length <= paper.length(REACH) {
                    tool.unusable = Some((paper.back(at), TOO_NEAR));
                    return Some(Act::Say(TOO_NEAR.into()));
                }
                tool.points.push(place);
                if is_line {
                    return None;
                }
                self.finish(sheet, place)
            }
            _ => self.finish(sheet, paper.back(at)),
        }
    }

    /// The command for what was drawn. `last` is the last click, which says for a section where one looks.
    fn finish(&mut self, sheet: &DrawnSheet, last: Place) -> Option<Act> {
        let tool = self.tool.take()?;
        let view = sheet.views.iter().find(|view| view.key == tool.view)?;
        let [from, to] = <[Place; 2]>::try_from(tool.points).ok()?;
        let room = past_the_parts(view, Box2::between(from, to));
        let (low, high) = (view.to_world(room.low), view.to_world(room.high));
        let of = &view.key;
        match tool.kind {
            Kind::Section => {
                let at = view.to_world(middle(from, to));
                let toward = toward_viewer(view, [from, to], last);
                let params = json!({ "view": "section", "of": of, "at": at, "toward": toward });
                self.asks("drawing.view_add", params)
            }
            Kind::Detail { is_round } => {
                let mut params = json!({ "view": "detail", "of": of, "from": low, "to": high });
                if let Some(params) = params.as_object_mut().filter(|_| is_round) {
                    params.insert("round".to_owned(), json!(true));
                }
                self.asks("drawing.view_add", params)
            }
            Kind::Piece => {
                let params = json!({ "view": of, "from": low, "to": high });
                self.asks("drawing.view_edit", params)
            }
        }
    }

    /// What is drawn with a tool so far, or the handles of the view that is chosen.
    pub(super) fn tool_marks(
        &self,
        ui: &Ui,
        painter: &Painter,
        sheet: &DrawnSheet,
        paper: Paper,
        response: &Response,
        language: Language,
    ) {
        let mark = Theme::LIGHT.selection_mark;
        let line = Stroke::new(1.5, mark);
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let pointer = pointer.filter(|_| response.contains_pointer() || response.dragged());
        let Some(tool) = &self.tool else {
            if !self.takes_points() {
                self.edges(ui, painter, sheet, paper, pointer);
            }
            return;
        };
        if let Some((place, why)) = &tool.unusable {
            let ink = Theme::LIGHT.ink;
            let why = painter.layout_no_wrap(why.get(language).to_owned(), theme::body(), ink);
            let room = Rect::from_min_size(paper.at(*place) + vec2(12.0, 12.0), why.size());
            let around = painter.clip_rect().shrink(space::M);
            let room = room.translate((around.max - room.max).min(Vec2::ZERO));
            painter.rect_filled(room.expand(space::S), widgets::CORNER, Theme::LIGHT.raised);
            painter.galley(room.min, why, ink);
        }
        let Some(at) = pointer else { return };
        let aimed = self.aimed(ui, sheet, paper, at);
        match tool.points.as_slice() {
            [] => {}
            [from] if tool.kind == Kind::Section => {
                painter.line_segment([paper.at(*from), paper.at(aimed.place)], line);
            }
            [from] => {
                let room = Box2::between(*from, aimed.place);
                let room = paper.rect(room);
                painter.rect_filled(room, 0, mark.gamma_multiply(0.10));
                if tool.kind == (Kind::Detail { is_round: true }) {
                    let radius = room.width().min(room.height()) / 2.0;
                    painter.circle_stroke(room.center(), radius, line);
                } else {
                    painter.rect_stroke(room, 0, line, StrokeKind::Middle);
                }
            }
            [from, to, ..] => {
                let ends = [*from, *to].map(|own| paper.at(own));
                painter.line_segment(ends, line);
                let looks = looks([*from, *to], paper.back(at));
                let looks = vec2(super::single(looks[0]), -super::single(looks[1]));
                for end in ends {
                    arrow(painter, end, looks, line);
                }
                return;
            }
        }
        if let Some((kind, place)) = aimed.sign {
            sign(painter, kind, paper.at(place), line);
        }
    }

    // ---- the edges of a view ----

    /// The view that is chosen, if a piece of it can be shown.
    fn framed(&self) -> Option<&DrawnView> {
        let mut chosen = self.chosen_things();
        let own = chosen.next()?;
        let is_only = chosen.next().is_none() && self.tool.is_none() && !own.is_hidden;
        let sheet = self
            .sheet()
            .filter(|_| is_only && self.moved.by.is_empty())?;
        let view = sheet.views.iter().find(|view| view.key == own.key);
        view.filter(|view| view.shows.is_flat)
    }

    /// The handle at a place of the screen. In the middle of the view there is none, however narrow it is: there one
    /// pulls the view.
    pub(super) fn edge_at(&self, paper: Paper, at: Pos2) -> Option<Side> {
        let view = self.framed()?;
        let room = room_of(view, paper);
        let off = at - room.center();
        // A quarter of the width on each side of the middle, so half of the view, belongs to no handle.
        let is_out =
            |side: i8, off: f32, wide: f32| side == 0 || f32::from(side) * off >= wide / 4.0;
        let own = HANDLES.iter().filter(|[right, up]| {
            is_out(*right, off.x, room.width()) && is_out(*up, -off.y, room.height())
        });
        let near = own.map(|side| (side, on_edge(view, paper, *side).distance(at)));
        let near = near.filter(|(_, off)| *off <= ON_HANDLE);
        let nearest = near.min_by(|one, other| one.1.total_cmp(&other.1));
        nearest.map(|(side, _)| *side)
    }

    /// What of the view is to be seen if this handle is let go here.
    fn pulled(
        &self,
        ui: &Ui,
        sheet: &DrawnSheet,
        paper: Paper,
        (side, at): (Side, Pos2),
    ) -> Option<(DrawnView, Box2)> {
        let view = self.framed()?;
        let aimed = self.aimed(ui, sheet, paper, at).place;
        let beyond = if view.shows.is_piece { 0.0 } else { BEYOND };
        let own = Box2 {
            low: view.low,
            high: view.high,
        };
        let mut own = own.wider(beyond);
        for (axis, side) in side.into_iter().enumerate() {
            let edge = match side {
                -1 => own.low.get_mut(axis),
                1 => own.high.get_mut(axis),
                _ => None,
            };
            if let (Some(edge), Some(aimed)) = (edge, aimed.get(axis)) {
                *edge = *aimed;
            }
        }
        Some((view.clone(), Box2::between(own.low, own.high)))
    }

    /// The command for a handle that was let go.
    pub(super) fn drop_edge(
        &mut self,
        ui: &Ui,
        sheet: &DrawnSheet,
        paper: Paper,
        pulled: (Side, Pos2),
    ) -> Option<Act> {
        let (view, room) = self.pulled(ui, sheet, paper, pulled)?;
        let (from, to) = (view.to_world(room.low), view.to_world(room.high));
        let params = json!({ "view": view.key, "from": from, "to": to });
        self.asks("drawing.view_edit", params)
    }

    fn edges(
        &self,
        ui: &Ui,
        painter: &Painter,
        sheet: &DrawnSheet,
        paper: Paper,
        pointer: Option<Pos2>,
    ) {
        let mark = Theme::LIGHT.selection_mark;
        let edge = Stroke::new(stroke::LINE, mark);
        match (self.hand, pointer) {
            (Some(Hand::Edge { side }), Some(at)) => {
                if let Some((_, room)) = self.pulled(ui, sheet, paper, (side, at)) {
                    let room = paper.rect(room);
                    painter.rect_filled(room, 0, mark.gamma_multiply(0.07));
                    painter.rect_stroke(room, 0, Stroke::new(1.5, mark), StrokeKind::Middle);
                }
            }
            (None, _) => {
                let Some(view) = self.framed() else { return };
                for side in HANDLES {
                    let at = on_edge(view, paper, side);
                    let square = Rect::from_center_size(at, Vec2::splat(2.0 * HANDLE));
                    painter.rect_filled(square, 0, egui::Color32::WHITE);
                    painter.rect_stroke(square, 0, edge, StrokeKind::Middle);
                }
            }
            _ => {}
        }
    }

    // ---- views in line ----

    /// The views that go along when the one that is chosen is moved, and how.
    pub(super) fn followers(&self) -> Vec<(String, Freedom)> {
        let Some(sheet) = self.sheet() else {
            return Vec::new();
        };
        let chosen: Vec<&str> = self
            .chosen_things()
            .filter(|thing| thing.can_move)
            .map(|thing| thing.key.as_str())
            .collect();
        let others = sheet.views.iter();
        let others = others.filter(|view| !chosen.contains(&view.key.as_str()));
        let found = others.filter_map(|view| {
            let holds =
                |own: &Option<String>| own.as_deref().is_some_and(|own| chosen.contains(&own));
            let freedom = match view.shows.held_by.each_ref().map(holds) {
                [true, true] => Freedom::Anywhere,
                [true, false] => Freedom::Along([1.0, 0.0]),
                [false, true] => Freedom::Along([0.0, 1.0]),
                [false, false] => return None,
            };
            Some((view.key.clone(), freedom))
        });
        found.collect()
    }

    /// Shows those as moved that go along with the one that was moved by this.
    pub(super) fn take_along(&mut self, by: Place) {
        for (key, freedom) in self.followers() {
            self.moved.by.insert(key, freedom.take(by));
        }
    }

    /// Holds a view that is in line with others in its line until it is pulled hard. Returns whether it is out of it.
    pub(super) fn hold_in_line(&self, way: &mut Vec2) -> bool {
        let mut things = self.movable();
        let (Some(own), None) = (things.next(), things.next()) else {
            return false;
        };
        let mut views = self.sheet().into_iter().flat_map(|sheet| &sheet.views);
        let Some(view) = views.find(|view| view.key == own.key) else {
            return false;
        };
        let [across, up] = view.shows.held_by.each_ref().map(Option::is_some);
        if across && way.x.abs() > TEAR || up && way.y.abs() > TEAR {
            return true;
        }
        if across {
            way.x = 0.0;
        }
        if up {
            way.y = 0.0;
        }
        false
    }

    // ---- what is typed while a view is chosen ----

    /// Tells a command about views which one is meant, and which parts, if nobody said so.
    pub fn fill_in_view(&self, id: &str, params: &mut serde_json::Map<String, Value>) {
        let name = match id {
            "drawing.view_edit" | "drawing.view_delete" => "view",
            "drawing.view_add" if params.get("view") == Some(&json!("detail")) => "of",
            _ => return,
        };
        if !params.contains_key(name)
            && let Some(view) = self.view_of_chosen()
        {
            params.insert(name.to_owned(), json!(view.key));
        }
        let asks_parts = params.get("parts").is_some_and(|how| how != "all");
        let parts = self.chosen_parts();
        if asks_parts && !params.contains_key("elements") && !parts.is_empty() {
            params.insert("elements".to_owned(), json!(parts));
        }
    }

    /// The view that everything belongs to that is chosen.
    pub(super) fn view_of_chosen(&self) -> Option<&DrawnView> {
        let sheet = self.sheet()?;
        let mut found: Option<&DrawnView> = None;
        for at in &self.chosen_at {
            let key = &sheet
                .things
                .get(super::hit::outwards(&sheet.things, *at).last()?)?
                .key;
            let view = sheet.views.iter().find(|view| view.key == *key)?;
            if found.is_some_and(|found| found.key != view.key) {
                return None;
            }
            found = Some(view);
        }
        found
    }

    /// The parts whose picture is chosen, if nothing else is.
    pub(super) fn chosen_parts(&self) -> Vec<u64> {
        let mut parts = Vec::new();
        for thing in self.chosen_things() {
            // Parts show the model as it is, so they can neither be moved nor hidden.
            if thing.can_move || thing.can_hide || thing.elements.is_empty() {
                return Vec::new();
            }
            parts.extend(&thing.elements);
        }
        parts.sort_unstable();
        parts.dedup();
        parts
    }
}

struct Aimed {
    place: Place,
    /// What was caught, and where.
    sign: Option<(points::Kind, Place)>,
}

fn room_of(view: &DrawnView, paper: Paper) -> Rect {
    paper.rect(Box2 {
        low: view.low,
        high: view.high,
    })
}

/// A rectangle whose sides caught at the outermost edges of a view goes a little past them: what lies on the edge of a
/// piece is not drawn, and nobody wants to lose the sill of a wall for having caught it well.
fn past_the_parts(view: &DrawnView, mut room: Box2) -> Box2 {
    if view.shows.is_piece {
        return room;
    }
    let lows = room.low.iter_mut().zip(view.low);
    lows.filter(|(own, edge)| (**own - edge).abs() < 1e-6)
        .for_each(|(own, _)| *own -= BEYOND);
    let highs = room.high.iter_mut().zip(view.high);
    highs
        .filter(|(own, edge)| (**own - edge).abs() < 1e-6)
        .for_each(|(own, _)| *own += BEYOND);
    room
}

fn on_edge(view: &DrawnView, paper: Paper, side: Side) -> Pos2 {
    let room = room_of(view, paper);
    let [right, up] = side.map(f32::from);
    room.center() + vec2(right * room.width() / 2.0, -up * room.height() / 2.0)
}

/// The way one looks at a section, on the paper and of length one: from the line to the side of this place.
fn looks(line: [Place; 2], at: Place) -> Place {
    let [along, up] = way(line[0], line[1]);
    let length = along.hypot(up).max(f64::MIN_POSITIVE);
    let sign = if is_left(line, at) { length } else { -length };
    // Nobody wants to read of minus nothing.
    [-up / sign + 0.0, along / sign + 0.0]
}

/// From a section to the one who looks at it, in the model.
fn toward_viewer(view: &DrawnView, line: [Place; 2], at: Place) -> [f64; 3] {
    let [right, up] = looks(line, at);
    let ([rx, ry, rz], [ux, uy, uz]) = (view.right, view.up);
    let own = [
        rx * right + ux * up,
        ry * right + uy * up,
        rz * right + uz * up,
    ];
    own.map(|own| 0.0 - own)
}

fn arrow(painter: &Painter, from: Pos2, way: Vec2, line: Stroke) {
    let tip = from + way * 26.0;
    painter.line_segment([from, tip], line);
    let across = vec2(way.y, -way.x) * 4.0;
    let back = tip - way * 9.0;
    let head = vec![tip, back + across, back - across];
    painter.add(Shape::convex_polygon(head, line.color, Stroke::NONE));
}

/// A button in the row, as low as that.
fn word(ui: &mut Ui, rect: Rect, label: &str, is_on: bool, theme: &Theme) -> Response {
    let id = ui.scope_id().with(("tool of views", label));
    let response = ui.interact(rect, id, Sense::click());
    let painter = ui.painter();
    let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    let ink = if is_on {
        painter.rect_filled(rect, widgets::CORNER, theme.rule);
        theme.on_rule
    } else {
        if response.hovered() || is_open {
            painter.rect_filled(rect, widgets::CORNER, theme.raised);
        }
        theme.ink
    };
    if response.has_focus() {
        widgets::focus_frame(painter, rect, theme);
    }
    let align = Align2::CENTER_CENTER;
    widgets::text_in(painter, rect, align, label, theme::body(), ink);
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_on, label));
    response.on_hover_cursor(CursorIcon::PointingHand)
}
