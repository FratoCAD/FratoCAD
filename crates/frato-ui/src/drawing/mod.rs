//! A plan of the drawing in the place of the model: its sheet as it is printed, what is chosen on it, and moving it.
//! Nothing here changes a plan. Whatever is to stay comes out as a command.

mod dimension;
mod dimension_sketch;
mod dimension_values;
mod fasteners;
mod hit;
mod paint;
mod panel;
pub(crate) mod points;
mod tools;
mod tools_groups;
mod tools_own;
mod tools_sketch;
mod tools_text;
mod tools_values;
mod view_panel;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use egui::{
    Align2, CursorIcon, Modifiers, PointerButton, Pos2, Rect, Response, Role, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use frato_command::{
    CommandHost, DocumentState, DrawingState, DrawingView, DrawnSheet, DrawnThing, Language,
    Message, Text,
};
use serde_json::json;

use crate::fit;
use crate::icons::{self, Icon};
use crate::prompt::Request;
use crate::theme::{self, Theme, size, space, stroke};
use crate::widgets;
pub(crate) use dimension::Asked;
use hit::{Box2, Index};
use paint::{Frame, Look, Painted, Pictures};
pub(crate) use panel::scale;
pub(crate) use tools_own::is_drawn;

/// A place on the paper: millimetres from its lower left corner to the right and up.
pub(crate) type Place = [f64; 2];

/// How far beside a line or a text a click still counts, and a point catches, in points of the screen.
const REACH: f32 = 4.0;
const REACH_OF_POINTS: f32 = 8.0;
/// How near something that is moved has to come to a line that it catches at.
const REACH_OF_CATCH: f32 = 6.0;
/// As long as the hand goes off the straight way by less than this, the thing stays level.
const LEVEL: f32 = 5.0;
/// Room around the paper when all of it is shown.
const MARGIN: f32 = 24.0;
/// Points of the screen for a millimetre on the paper.
const MOST_ZOOM: f32 = 60.0;
/// How long the wheel has to turn for the same step as in the model.
const WHEEL: f32 = 0.0015;

const WORKING: Text = Text::new("being redrawn …", "wird neu gezeichnet …");
const FIRST: Text = Text::new("The plan is being drawn …", "Der Plan wird gezeichnet …");
const STAYS: Text = Text::new(
    "This cannot be moved on the plan.",
    "Das lässt sich auf dem Plan nicht verschieben.",
);
pub(crate) const CHOOSE_FIRST: Text = Text::new(
    "Click first on the plan what is meant.",
    "Klick zuerst auf dem Plan an, was gemeint ist.",
);
const ONLY_UP: Text = Text::new(
    "This can only be moved up and down.",
    "Das lässt sich nur nach oben und unten verschieben.",
);
const ONLY_ACROSS: Text = Text::new(
    "This can only be moved to the right and left.",
    "Das lässt sich nur nach rechts und links verschieben.",
);
const IS_SEEN: Text = Text::new(
    "This cannot be hidden on a plan: it shows the model.",
    "Das lässt sich auf einem Plan nicht ausblenden: Es zeigt das Modell.",
);
const PLAN: Text = Text::new("Plan", "Plan");
const NOTICES: Text = Text::new("Notes on this plan", "Hinweise zu diesem Plan");
/// So long after the last turn of the wheel, in seconds, the lines get their right widths again.
const REST: f64 = 0.12;
/// Arrow keys go one millimetre on the paper, with Shift ten.
const STEP: f64 = 1.0;
const LONG_STEP: f64 = 10.0;

#[expect(
    clippy::cast_possible_truncation,
    reason = "millimetres on a sheet of paper"
)]
pub(crate) fn single(value: f64) -> f32 {
    value as f32
}

/// Where a thing can go.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Freedom {
    Anywhere,
    /// Only along this line.
    Along(Place),
}

impl Freedom {
    fn of(thing: &DrawnThing) -> Self {
        thing.direction.map_or(Self::Anywhere, Self::Along)
    }

    /// How much of a way it goes along.
    fn take(self, by: Place) -> Place {
        let Self::Along([along, high]) = self else {
            return by;
        };
        let [right, up] = by;
        let square = along * along + high * high;
        if square <= 0.0 {
            return by;
        }
        let share = (right * along + up * high) / square;
        // Nobody wants to read of minus nothing.
        [share * along + 0.0, share * high + 0.0]
    }

    /// Why it does not go across.
    fn says(self) -> Text {
        match self {
            Self::Along([along, high]) if high == 0.0 && along != 0.0 => ONLY_ACROSS,
            Self::Along([along, high]) if along == 0.0 && high != 0.0 => ONLY_UP,
            _ => STAYS,
        }
    }
}

/// Where the paper lies on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Paper {
    /// Its lower left corner.
    corner: Pos2,
    /// Points of the screen for a millimetre.
    zoom: f32,
}

impl Paper {
    fn at(&self, [x, y]: Place) -> Pos2 {
        self.corner + vec2(single(x), -single(y)) * self.zoom
    }

    fn all_at(&self, points: &[Place], [right, up]: Place, to: &mut Vec<Pos2>) {
        to.clear();
        let moved = points.iter().map(|[x, y]| self.at([x + right, y + up]));
        to.extend(moved.filter(|at| at.x.is_finite() && at.y.is_finite()));
    }

    fn back(&self, at: Pos2) -> Place {
        let way = (at - self.corner) / self.zoom;
        [f64::from(way.x), f64::from(-way.y)]
    }

    fn rect(&self, room: Box2) -> Rect {
        Rect::from_two_pos(self.at(room.low), self.at(room.high))
    }

    /// Points of the screen in millimetres of the paper.
    fn length(&self, points: f32) -> f64 {
        f64::from(points / self.zoom)
    }
}

/// How somebody left a plan. Without it all of the paper is shown, whatever size the window has.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sight {
    zoom: f32,
    /// The place on the paper that is in the middle of the window.
    centre: Place,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hand {
    /// Things go along with the pointer. `own` is the one that was taken hold of.
    Things { own: usize, from: Pos2 },
    /// It cannot be moved, and that was said.
    Nothing,
    /// A frame around what is to be chosen.
    Frame { from: Pos2 },
    /// An edge or a corner of the view that is chosen.
    Edge { side: tools::Side },
    /// A point of the dimension that is chosen, by its place among them.
    Point { index: usize },
}

/// The last click, for the next one at the same place.
#[derive(Debug, Clone, PartialEq)]
struct Click {
    at: Pos2,
    key: String,
}

/// Things that go by the same way, as the command will say it.
#[derive(Debug, Clone, PartialEq)]
struct Move {
    drawing: u64,
    things: Vec<String>,
    by: Place,
    /// A view leaves the line in which it stands with others.
    is_alone: bool,
}

impl From<Move> for Act {
    fn from(own: Move) -> Self {
        let [right, up] = own.by;
        let mut params =
            json!({ "drawing": own.drawing, "things": own.things, "right": right, "up": up });
        if let Some(params) = params.as_object_mut().filter(|_| own.is_alone) {
            params.insert("in_line".to_owned(), json!(false));
        }
        Self::Run(Request {
            id: "drawing.move",
            params,
        })
    }
}

/// What was moved and not drawn anew yet.
#[derive(Debug, Clone, Default)]
struct Moved {
    /// How far each thing, in millimetres.
    by: BTreeMap<String, Place>,
    /// Frames in which nothing was worked out although the sheet is still the old one.
    idle: u8,
}

/// What somebody did on the plan.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Act {
    Run(Request),
    /// Let the command ask for its values.
    Begin(&'static str),
    /// Go to the model and show these parts.
    Parts(Vec<u64>),
    Say(Message),
    /// The running command gets this point of the model.
    Point([f64; 3]),
    /// It has all its points.
    End,
    /// It gets this text.
    Text(String),
    /// Nobody wants it any more.
    Leave,
    /// Starts the command of a word.
    Tool(&'static str),
    /// Puts the symbol of this name onto the plan.
    Symbol(String),
}

/// The colours and the language.
#[derive(Clone, Copy)]
pub(crate) struct Around<'a> {
    pub theme: &'a Theme,
    pub language: Language,
}

/// The plan that is open, if one is, with everything the window knows about it.
#[derive(Default)]
pub(crate) struct Board {
    open: Option<u64>,
    /// Which drawing the plans are of, see [`DocumentState::drawing`].
    document: Option<u64>,
    sights: HashMap<u64, Sight>,
    state: DrawingState,
    index: Index,
    /// Of the sheet that `index` is about.
    indexed: Option<(u64, u64)>,
    painted: Painted,
    pictures: Pictures,
    /// The keys of what is chosen.
    chosen: Vec<String>,
    /// Their places among the things of the sheet, in rising order.
    chosen_at: Vec<usize>,
    /// How each thing looks, for the count of `looks` beside it.
    seen_as: (u64, Arc<[Look]>),
    /// Goes up with every change of what is chosen, moved or carried.
    looks: u64,
    hand: Option<Hand>,
    click: Option<Click>,
    moved: Moved,
    /// What an arrow key that is still held has moved: one command for the whole press.
    stepped: Option<Move>,
    is_list_open: bool,
    /// What the status line says about the pointer: the view and the place in the model.
    pointer: Option<Pointer>,
    /// What the pointer catches in this frame.
    caught: Option<(points::Kind, Place)>,
    /// The place that was caught last, and what it belongs to.
    named: Option<(Place, Option<Message>)>,
    /// When the wheel was turned last.
    zoomed: Option<f64>,
    /// The paper as it was drawn last.
    paper: Option<Paper>,
    /// What somebody draws just now for the views of the plan.
    tool: Option<tools::Tool>,
    /// The key of the view that was clicked with the right button last, for its menu.
    menu_at: Option<String>,
    /// A view that is added shows what is chosen in the model.
    is_of_chosen: bool,
    /// The key of a view and the name that somebody types for it.
    naming: Option<(String, String)>,
    asking: dimension::Asking,
    places: Option<dimension::Places>,
    about: dimension_values::About,
    /// The place that a click means in this frame, while points are clicked or pulled.
    aimed: Option<Place>,
    /// The same in the model.
    aimed_at: Option<[f64; 3]>,
    /// The command that puts something on the plan just now, with what it was told.
    begun: Option<(&'static str, serde_json::Value)>,
    writing: Option<tools_text::Writing>,
    /// The key of the text that somebody wants to change.
    to_change: Option<String>,
    /// What was just put on the plan. It is chosen as soon as the sheet has it.
    made: Vec<String>,
    /// A point there would hang on nothing.
    is_loose: bool,
    /// The last click was a point. A second one right after it is no double click on the plan.
    is_answer: bool,
    copied: Option<tools_groups::Copied>,
    /// Ctrl+V was answered when it was pressed.
    is_pasted: bool,
    /// When Ctrl was last held, in seconds, and whether V went down as a letter.
    held: (f64, bool),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pointer {
    pub view: String,
    pub scale: f64,
    pub coordinates: Vec<(char, f64)>,
}

impl Board {
    pub fn open(&self) -> Option<u64> {
        self.open
    }

    /// Goes to a plan, or with `None` to the model.
    pub fn go(&mut self, drawing: Option<u64>) {
        if self.open == drawing {
            return;
        }
        self.open = drawing;
        self.state = DrawingState::default();
        self.index = Index::default();
        self.indexed = None;
        self.painted.forget();
        self.pictures = Pictures::default();
        self.moved = Moved::default();
        self.pointer = None;
        self.is_list_open = false;
        self.paper = None;
        self.tool = None;
        self.menu_at = None;
        self.is_of_chosen = false;
        self.naming = None;
        self.asking = dimension::Asking::default();
        self.places = None;
        self.about = dimension_values::About::default();
        self.writing = None;
        self.to_change = None;
        self.made.clear();
        self.choose_nothing();
        self.looks += 1;
    }

    pub fn is_working(&self) -> bool {
        self.open.is_some() && self.state.is_working
    }

    /// The picture of this frame. It never waits; while a new one is worked out, the old one stays.
    pub fn look(
        &mut self,
        host: &mut dyn CommandHost,
        document: &DocumentState,
        plans: &[DrawingView],
    ) {
        if self.document != Some(document.drawing) {
            if self.document.is_some() {
                // The plans of another drawing have the same numbers.
                self.go(None);
                self.stepped = None;
                self.copied = None;
                self.sights.clear();
            }
            self.document = Some(document.drawing);
        }
        // A plan that comes later can get the number of one that is gone.
        (self.sights).retain(|own, _| plans.iter().any(|plan| plan.id == *own));
        let Some(open) = self.open else {
            return;
        };
        let Some(state) = host.drawing_sheet(open) else {
            self.go(None);
            return;
        };
        let before = self.state.sheet.take();
        self.state = DrawingState {
            sheet: state.sheet.or_else(|| before.clone()),
            ..state
        };
        let Some(sheet) = self.state.sheet.clone() else {
            return;
        };
        let now = Some((open, sheet.revision));
        if self.indexed != now {
            self.index = Index::new(&sheet);
            self.indexed = now;
            self.click = None;
            self.moved = Moved::default();
            // The key that is still held has not told the drawing yet.
            if let Some(own) = &self.stepped {
                let things = sheet.things.iter();
                let things = things.filter(|thing| own.things.contains(&thing.key));
                let ways = things.map(|thing| (thing.key.clone(), Freedom::of(thing).take(own.by)));
                self.moved.by = ways.collect();
            }
            // What was just hidden is not chosen any more; what was chosen to see its place still is.
            let hidden = |sheet: &DrawnSheet| -> HashSet<String> {
                let hidden = sheet.things.iter().filter(|thing| thing.is_hidden);
                hidden.map(|thing| thing.key.clone()).collect()
            };
            let was_hidden = before.as_deref().map(hidden).unwrap_or_default();
            let there = sheet.things.iter();
            let there = there.filter(|thing| !thing.is_hidden || was_hidden.contains(&thing.key));
            let there: HashSet<&str> = there.map(|thing| thing.key.as_str()).collect();
            self.chosen.retain(|key| there.contains(key.as_str()));
            if let Some(before) = &before {
                self.choose_new_view(before, &sheet);
            }
            self.find_chosen();
            let made = std::mem::take(&mut self.made);
            if !made.is_empty() && made.iter().all(|key| there.contains(key.as_str())) {
                self.choose(made);
            }
            // What is in the hand stays there, wherever it stands on the new sheet.
            if let Some(Hand::Things { own, from }) = self.hand {
                let key = before.as_ref().and_then(|before| before.things.get(own));
                let is_same = |thing: &DrawnThing| key.is_some_and(|key| key.key == thing.key);
                let own = sheet.things.iter().position(is_same);
                self.hand = own.map(|own| Hand::Things { own, from });
            }
            // A point of a dimension may be another one now, or lie elsewhere.
            self.hand = self.hand.filter(|hand| !matches!(hand, Hand::Point { .. }));
            self.looks += 1;
        } else if !self.moved.by.is_empty() && !self.state.is_working && self.stepped.is_none() {
            // The command did not change the sheet, so nothing is to look moved.
            self.moved.idle += 1;
            if self.moved.idle > 2 {
                self.put_down();
            }
        }
        self.look_at_chosen(host);
    }

    /// Something was put on the plan and is to be chosen, as the command says it.
    pub fn choose_made(&mut self, made: &serde_json::Value) {
        // It can stand on another plan, where the keys mean something else.
        let is_here = made
            .get("drawing")
            .is_none_or(|own| own.as_u64() == self.open);
        let made = made.get("things").filter(|_| is_here);
        let made = made.and_then(serde_json::Value::as_array);
        let made = made.into_iter().flatten().filter_map(|key| key.as_str());
        self.made = made.map(str::to_owned).collect();
    }

    /// A move was refused.
    pub fn put_down(&mut self) {
        self.moved = Moved::default();
        self.looks += 1;
    }

    pub fn sheet(&self) -> Option<&Arc<DrawnSheet>> {
        self.state.sheet.as_ref()
    }

    pub fn chosen(&self) -> &[String] {
        &self.chosen
    }

    /// Whether Esc has something to let go of.
    pub fn has_something(&self) -> bool {
        let is_busy = self.tool.is_some() || self.places.is_some();
        !self.chosen.is_empty() || self.hand.is_some() || is_busy
    }

    /// Puts back what is in the hand; without that nothing is chosen any more.
    pub fn let_go(&mut self) {
        if self.hand.take().is_some() {
            self.looks += 1;
        } else if self.tool.take().is_none() && self.places.take().is_none() {
            self.choose_nothing();
        }
    }

    pub fn choose_nothing(&mut self) {
        self.choose(Vec::new());
        self.click = None;
        self.hand = None;
    }

    fn choose(&mut self, keys: Vec<String>) {
        if self.chosen != keys {
            self.places = None;
            self.chosen = keys;
            self.find_chosen();
            self.looks += 1;
        }
    }

    /// A view that has just come onto the plan is chosen, so that it can be seen and moved at once.
    fn choose_new_view(&mut self, before: &DrawnSheet, now: &DrawnSheet) {
        let is_old = |key: &String| before.views.iter().any(|view| view.key == *key);
        let mut new = now.views.iter().filter(|view| !is_old(&view.key));
        if let (Some(view), None, None) = (new.next(), new.next(), self.hand) {
            self.chosen = vec![view.key.clone()];
        }
    }

    /// Looks up where the chosen things stand on the sheet, once for each sheet and each choice.
    fn find_chosen(&mut self) {
        let keys: HashSet<&str> = self.chosen.iter().map(String::as_str).collect();
        let things = self.sheet().into_iter().flat_map(|sheet| &sheet.things);
        let things = things.enumerate();
        let chosen = things.filter(|(_, thing)| keys.contains(thing.key.as_str()));
        self.chosen_at = chosen.map(|(index, _)| index).collect();
    }

    fn is_chosen(&self, index: usize) -> bool {
        self.chosen_at.binary_search(&index).is_ok()
    }

    fn things(&self) -> &[DrawnThing] {
        self.sheet().map_or(&[], |sheet| sheet.things.as_slice())
    }

    /// The things that are chosen, as they are on the sheet now.
    fn chosen_things(&self) -> impl Iterator<Item = &DrawnThing> {
        let things = self.things();
        self.chosen_at.iter().filter_map(move |at| things.get(*at))
    }

    /// Those that a pull or a key moves. What belongs to one of them goes along with it.
    fn movable(&self) -> impl Iterator<Item = &DrawnThing> {
        let things = self.things();
        let can_move = move |at: &usize| things.get(*at).is_some_and(|thing| thing.can_move);
        let all = self.chosen_at.iter().copied().filter(can_move);
        let all = all.filter(move |at| {
            let mut around = hit::outwards(things, *at).skip(1);
            !around.any(|at| self.is_chosen(at) && can_move(&at))
        });
        all.filter_map(move |at| things.get(at))
    }

    /// All of the paper.
    pub fn show_all(&mut self) {
        if let Some(open) = self.open {
            self.sights.remove(&open);
        }
    }

    pub fn pointer(&self) -> Option<&Pointer> {
        self.pointer.as_ref()
    }

    /// Takes off the plan what is chosen, for the key Del: what somebody put there goes, what the program draws is
    /// hidden. Says why if there is nothing that can go.
    pub fn hide(&self) -> Vec<Act> {
        let Some(open) = self.open.filter(|_| !self.chosen.is_empty()) else {
            return vec![Act::Say(CHOOSE_FIRST.into())];
        };
        let things = self.chosen_things();
        let (own, others): (Vec<_>, Vec<_>) = things.partition(|thing| Self::is_own(&thing.key));
        let own: Vec<&String> = own.into_iter().map(|thing| &thing.key).collect();
        let others = others.into_iter().filter(|thing| thing.can_hide);
        let others: Vec<&String> = others.map(|thing| &thing.key).collect();
        let both = [("drawing.remove", own), ("drawing.hide", others)];
        let both = both.into_iter().filter(|(_, keys)| !keys.is_empty());
        let acts = both.map(|(id, keys)| {
            let params = json!({ "drawing": open, "things": keys });
            Act::Run(Request { id, params })
        });
        let acts: Vec<Act> = acts.collect();
        if acts.is_empty() {
            return vec![Act::Say(IS_SEEN.into())];
        }
        acts
    }

    /// Moves what is chosen by an arrow key. The command follows when the key is let go.
    pub fn step(&mut self, way: Vec2, is_long: bool) -> Option<Act> {
        if self.chosen.is_empty() {
            return None;
        }
        let far = if is_long { LONG_STEP } else { STEP };
        let by = [f64::from(way.x) * far, f64::from(way.y) * far];
        let own = match self.move_by(by) {
            Ok(own) => own,
            Err(message) => return Some(Act::Say(message)),
        };
        let before = self.stepped.take();
        match before {
            Some(before) if before.drawing == own.drawing && before.things == own.things => {
                let ([right, up], [more, higher]) = (before.by, own.by);
                let by = [right + more, up + higher];
                self.stepped = Some(Move { by, ..own });
                None
            }
            before => {
                self.stepped = Some(own);
                before.map(Act::from)
            }
        }
    }

    /// The command for all steps of an arrow key.
    pub fn end_steps(&mut self) -> Option<Act> {
        // There and back again is no step.
        let own = self.stepped.take()?;
        (own.by != [0.0; 2]).then(|| own.into())
    }

    /// Shows what is chosen as moved, and gives the command for it; or says why nothing goes that way.
    fn move_by(&mut self, by: Place) -> Result<Move, Message> {
        let movable: Vec<(Freedom, &str)> = self
            .movable()
            .map(|thing| (Freedom::of(thing), thing.key.as_str()))
            .collect();
        let (Some(drawing), Some((first, _))) = (self.open, movable.first().copied()) else {
            return Err(STAYS.into());
        };
        let is_same = movable.iter().all(|(freedom, _)| *freedom == first);
        let ways = movable
            .iter()
            .map(|(freedom, key)| (*key, freedom.take(by)));
        let ways = ways.filter(|(_, way)| *way != [0.0; 2]);
        let ways: Vec<(String, Place)> = ways.map(|(key, way)| (key.to_owned(), way)).collect();
        if ways.is_empty() {
            return Err(if is_same { first.says() } else { STAYS }.into());
        }
        for (key, [right, up]) in &ways {
            let [own_right, own_up] = self.moved.by.entry(key.clone()).or_default();
            *own_right += right;
            *own_up += up;
        }
        self.moved.idle = 0;
        self.looks += 1;
        Ok(Move {
            drawing,
            things: ways.into_iter().map(|(key, _)| key).collect(),
            by: if is_same { first.take(by) } else { by },
            is_alone: false,
        })
    }

    /// How each thing of the sheet looks now. What a chain does, its values do as well.
    fn all_looks(&mut self, sheet: &DrawnSheet) -> Arc<[Look]> {
        if self.seen_as.0 != self.looks {
            self.seen_as = (self.looks, self.new_looks(sheet));
        }
        Arc::clone(&self.seen_as.1)
    }

    fn new_looks(&self, sheet: &DrawnSheet) -> Arc<[Look]> {
        let is_moving = matches!(self.hand, Some(Hand::Things { .. }));
        let followers = if is_moving {
            self.followers()
        } else {
            Vec::new()
        };
        let of = |index: usize| {
            let mut look = Look::default();
            for own in hit::outwards(&sheet.things, index) {
                let Some(thing) = sheet.things.get(own) else {
                    break;
                };
                if self.is_chosen(own) {
                    look.is_chosen = true;
                    if is_moving && thing.can_move {
                        // The outermost one takes the others along.
                        look.carried = Some(Freedom::of(thing));
                    }
                }
                let mut follows = followers.iter();
                if let Some((_, how)) = follows.find(|(key, _)| *key == thing.key) {
                    look.carried = Some(*how);
                }
                if let Some([right, up]) = self.moved.by.get(&thing.key) {
                    let [own_right, own_up] = &mut look.shift;
                    *own_right += right;
                    *own_up += up;
                }
            }
            look
        };
        (0..sheet.things.len()).map(of).collect()
    }

    /// Draws the plan and takes what the pointer does.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        host: &mut dyn CommandHost,
        around: Around<'_>,
    ) -> Vec<Act> {
        let Around { theme, language } = around;
        let whole = ui.max_rect();
        let painter = ui.painter().with_clip_rect(whole);
        painter.rect_filled(whole, 0, ground(theme));
        let response = ui.interact(
            whole,
            ui.scope_id().with("plan"),
            Sense::click_and_drag().union(Sense::hover()),
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, PLAN.get(language)));
        self.pointer = None;
        self.caught = None;
        self.aimed = None;
        self.aimed_at = None;
        self.is_loose = false;
        let Some(sheet) = self.state.sheet.clone().filter(|sheet| is_paper(sheet)) else {
            let word = match &self.state.refused {
                Some(refused) => refused.get(language),
                None => FIRST.get(language),
            };
            let room = Rect::from_center_size(whole.center(), whole.size() - Vec2::splat(64.0));
            let ink = theme.ink_quiet;
            let words = painter.layout(word.to_owned(), theme::body(), ink, room.width().max(80.0));
            painter.galley(whole.center() - words.size() / 2.0, words, ink);
            return Vec::new();
        };
        let mut acts = Vec::new();
        let paper = self.sight(ui, whole, &sheet, &response);
        self.paper = Some(paper);
        self.pointer_work(ui, host, &sheet, paper, &response, &mut acts);
        let carried = self.carried(ui, &sheet, paper);

        let page = paper.rect(Box2 {
            low: [0.0; 2],
            high: sheet.size,
        });
        painter.rect_filled(page.translate(vec2(3.0, 4.0)), 0, shadow(theme));
        painter.rect_filled(page, 0, egui::Color32::WHITE);
        let edge = Stroke::new(stroke::LINE, theme.outline);
        painter.rect_stroke(page, 0, edge, StrokeKind::Outside);
        let looks = self.all_looks(&sheet);
        let rest = self
            .zoomed
            .map(|zoomed| zoomed + REST - ui.input(|input| input.time));
        let rest = rest.filter(|rest| *rest > 0.0);
        if let Some(rest) = rest {
            ui.request_repaint_after_secs(single(rest));
        }
        let frame = Frame {
            drawing: self.open.unwrap_or_default(),
            sheet: &sheet,
            paper,
            is_zooming: rest.is_some(),
            seen: whole,
            looks: (&looks, self.looks),
            carried: carried.by,
        };
        painter.extend(self.painted.shapes(&frame, ui.pixels_per_point()));
        painter.extend(self.pictures.shapes(&frame, ui.ctx()));
        painter.extend(paint::texts(&frame, &painter));
        self.marks(ui, &painter, &frame, &carried, &response);
        self.tool_marks(ui, &painter, &sheet, paper, &response, language);
        self.sketch(&painter, host, (&sheet, paper), language);
        self.field(ui, paper, whole, language, &mut acts);
        self.menu_of_view((&sheet, paper), &response, around, &mut acts);
        let tools = self.tools(ui, whole, host, around, &mut acts);
        self.words(ui, whole, tools, around);
        acts
    }

    /// Where the paper lies, after what the wheel and the hand did to it.
    fn sight(&mut self, ui: &Ui, whole: Rect, sheet: &DrawnSheet, response: &Response) -> Paper {
        let [width, height] = sheet.size;
        // The line with notes lies over the upper edge. It has its room also while there are none: nothing jumps away
        // under the pointer when they come and go.
        let strip = size::ROW;
        let room = (whole.shrink(MARGIN).size() - vec2(0.0, strip)).max(Vec2::splat(16.0));
        let fitting = (room.x / single(width)).min(room.y / single(height));
        let fitting = fit::within(fitting, 0.001, MOST_ZOOM);
        let lower = f64::from(strip / 2.0 / fitting);
        let centre = [width / 2.0, height / 2.0 + lower];
        let mut sight = Sight {
            zoom: fitting,
            centre,
        };
        let open = self.open.unwrap_or_default();
        let mut is_own = false;
        if let Some(own) = self.sights.get(&open) {
            (sight, is_own) = (*own, true);
        }
        let paper = |sight: Sight| {
            let [x, y] = sight.centre;
            Paper {
                corner: whole.center() + vec2(-single(x), single(y)) * sight.zoom,
                zoom: sight.zoom,
            }
        };
        let pans = [PointerButton::Middle, PointerButton::Secondary];
        if pans.iter().any(|button| response.dragged_by(*button)) {
            let way = response.drag_delta();
            if way != Vec2::ZERO {
                let [x, y] = sight.centre;
                let [right, up] = [way.x, way.y].map(|way| f64::from(way / sight.zoom));
                sight.centre = [x - right, y + up];
                is_own = true;
            }
            ui.set_cursor_icon(CursorIcon::Grabbing);
        }
        if let Some(at) = response.hover_pos() {
            let (wheel, pinch) =
                ui.input(|input| (input.smooth_scroll_delta.y, input.zoom_delta()));
            let factor = (wheel * WHEEL).exp() * pinch;
            if (factor - 1.0).abs() > 1e-5 {
                let under = paper(sight).back(at);
                let least = (fitting * 0.2).min(MOST_ZOOM);
                sight.zoom = fit::within(sight.zoom * factor, least, MOST_ZOOM);
                // What is under the pointer stays there.
                let now = paper(sight).back(at);
                let ([x, y], [ux, uy], [nx, ny]) = (sight.centre, under, now);
                sight.centre = [x + ux - nx, y + uy - ny];
                is_own = true;
                self.zoomed = Some(ui.input(|input| input.time));
            }
        }
        if is_own {
            // Some of the paper always stays in sight.
            let [x, y] = sight.centre;
            sight.centre = [x.clamp(0.0, width), y.clamp(0.0, height)];
            self.sights.insert(open, sight);
        }
        paper(sight)
    }

    /// The innermost thing at a place of the screen: what is drawn there, else what is drawn around it.
    fn hit(&self, sheet: &DrawnSheet, paper: Paper, at: Pos2) -> Option<usize> {
        let place = paper.back(at);
        let hit = self.index.hit(sheet, place, paper.length(REACH));
        hit.or_else(|| self.index.around(sheet, place))
    }

    fn pointer_work(
        &mut self,
        ui: &Ui,
        host: &mut dyn CommandHost,
        sheet: &DrawnSheet,
        paper: Paper,
        response: &Response,
        acts: &mut Vec<Act>,
    ) {
        // While the sheet is pushed or something is pulled nobody reads what is under the pointer.
        if let Some(at) = response.hover_pos().filter(|_| !response.dragged()) {
            let point = points::nearest(sheet, paper.back(at), paper.length(REACH_OF_POINTS));
            self.caught = point.kind.map(|kind| (kind, point.at));
            self.pointer = point.view.map(|view| Pointer {
                view: view.name.clone(),
                scale: view.scale,
                coordinates: points::coordinates(&point),
            });
        }
        if self.tool.is_some() {
            self.use_tool(ui, sheet, paper, response, acts);
            return;
        }
        let takes_points = self.takes_points();
        if takes_points || matches!(self.hand, Some(Hand::Point { .. })) {
            self.take_points(ui, host, (sheet, paper), response, acts);
        }
        if takes_points {
            return;
        }
        let modifiers = ui.input(|input| input.modifiers);
        let is_double = response.double_clicked_by(PointerButton::Primary);
        if let Some(at) = response.interact_pointer_pos()
            && response.clicked_by(PointerButton::Primary)
            && self.edge_at(paper, at).is_none()
        {
            if std::mem::take(&mut self.is_answer) && is_double {
                return;
            }
            let written = is_double
                .then(|| self.written_at(sheet, paper, at))
                .flatten();
            if let Some(key) = written {
                self.change_text(key);
                return;
            }
            if is_double && let Some(part) = self.part_at(host, sheet, paper, at) {
                acts.push(Act::Parts(vec![part]));
                return;
            }
            // On a point that can be pulled nothing else is meant.
            if self.handle_at(paper, at).is_none() {
                self.click_at(sheet, paper, at, modifiers);
            }
        }
        if response.drag_started_by(PointerButton::Primary)
            && let Some(from) = ui.input(|input| input.pointer.press_origin())
        {
            self.take_hold(sheet, paper, (from, modifiers.command), acts);
        }
        if response.drag_stopped_by(PointerButton::Primary) {
            let carried = self.carried(ui, sheet, paper);
            if let (Some(Hand::Edge { side }), Some(to)) =
                (self.hand, response.interact_pointer_pos())
            {
                acts.extend(self.drop_edge(ui, sheet, paper, (side, to)));
            }
            if let (Some(Hand::Point { index }), Some(to)) =
                (self.hand, response.interact_pointer_pos())
            {
                acts.extend(self.drop_point(ui, (sheet, paper), index, to));
            }
            let hand = self.hand.take();
            self.looks += 1;
            match hand {
                Some(Hand::Things { .. }) => {
                    if carried.by != [0.0; 2] {
                        if !carried.is_torn {
                            self.take_along(carried.by);
                        }
                        let own = self.move_by(carried.by).map(|own| Move {
                            is_alone: carried.is_torn,
                            ..own
                        });
                        acts.push(own.map_or_else(Act::Say, Act::from));
                    } else if let Some(why) = carried.stays {
                        acts.push(Act::Say(why.into()));
                    }
                }
                Some(Hand::Frame { from }) => {
                    if let Some(to) = response.interact_pointer_pos() {
                        self.take_framed(sheet, paper, [from, to], modifiers);
                    }
                }
                Some(Hand::Nothing | Hand::Edge { .. } | Hand::Point { .. }) | None => {}
            }
        }
        let hover = response.hover_pos().filter(|_| self.hand.is_none());
        let is_on_point = hover.is_some_and(|at| self.handle_at(paper, at).is_some());
        if is_on_point || matches!(self.hand, Some(Hand::Things { .. })) {
            ui.set_cursor_icon(CursorIcon::Move);
        }
        let hover = response.hover_pos().filter(|_| self.hand.is_none());
        let is_on_edge = hover.is_some_and(|at| self.edge_at(paper, at).is_some());
        if is_on_edge || matches!(self.hand, Some(Hand::Edge { .. })) {
            ui.set_cursor_icon(CursorIcon::Crosshair);
        }
    }

    /// The part that is seen at a place. A dimension or a number over it is not the part, and somebody who clicks there
    /// quickly wants what it belongs to.
    fn part_at(
        &self,
        host: &mut dyn CommandHost,
        sheet: &DrawnSheet,
        paper: Paper,
        at: Pos2,
    ) -> Option<u64> {
        let hit = self.hit(sheet, paper, at);
        let thing = hit.and_then(|hit| sheet.things.get(hit));
        let is_view = |thing: &&DrawnThing| sheet.views.iter().any(|view| view.key == thing.key);
        let thing = thing.filter(|thing| !is_view(thing));
        // A part shows the model as it is, so it can neither be moved nor hidden.
        if thing.is_some_and(|thing| thing.can_move || thing.can_hide) {
            return None;
        }
        let part = host.drawing_part_at(self.open?, paper.back(at));
        part.or_else(|| thing?.elements.first().copied())
    }

    fn click_at(&mut self, sheet: &DrawnSheet, paper: Paper, at: Pos2, modifiers: Modifiers) {
        let Some(hit) = self.hit(sheet, paper, at) else {
            if !modifiers.command {
                self.choose_nothing();
            }
            return;
        };
        let key = |index: usize| sheet.things.get(index).map(|thing| thing.key.clone());
        let group = tools_groups::with_group(sheet, hit);
        if modifiers.command {
            let mut chosen = self.chosen.clone();
            if let Some(group) = group {
                let is_all = group.iter().all(|key| chosen.contains(key));
                chosen.retain(|key| !group.contains(key));
                if !is_all {
                    chosen.extend(group);
                }
            } else if let Some(key) = key(hit) {
                match chosen.iter().position(|own| *own == key) {
                    Some(index) => drop(chosen.remove(index)),
                    None => chosen.push(key),
                }
            }
            self.click = None;
            self.choose(chosen);
            return;
        }
        // Once more at the same place means what the thing belongs to, and after the view the thing itself again.
        let before = self.click.take();
        let before = before.filter(|before| before.at.distance(at) <= REACH);
        // A group is chosen first, and the thing itself by the second click.
        if let Some(group) = group {
            let is_first = before.is_none();
            if is_first || self.chosen == group && group.len() > 1 {
                if let Some(key) = key(hit) {
                    self.choose(if is_first { group } else { vec![key.clone()] });
                    self.click = Some(Click { at, key });
                }
                return;
            }
        }
        let before = before.filter(|before| self.chosen == [before.key.as_str()]);
        let next = before.and_then(|before| {
            let mut ways = hit::outwards(&sheet.things, hit);
            ways.find(|index| key(*index).is_some_and(|key| key == before.key))?;
            ways.next()
        });
        let Some(key) = key(next.unwrap_or(hit)) else {
            return;
        };
        self.choose(vec![key.clone()]);
        self.click = Some(Click { at, key });
    }

    /// The view of which somebody takes hold: at its parts, or at something else that is drawn in it and stays there.
    fn view_held(&self, sheet: &DrawnSheet, place: Place, hit: Option<usize>) -> Option<usize> {
        let view = |index: usize| {
            let thing = sheet.things.get(index).filter(|thing| thing.can_move)?;
            sheet.views.iter().find(|view| view.key == thing.key)
        };
        let own = hit.or_else(|| self.index.around(sheet, place))?;
        let own = hit::outwards(&sheet.things, own).find(|at| view(*at).is_some())?;
        let room = view(own).map(|view| Box2 {
            low: view.low,
            high: view.high,
        })?;
        (hit.is_some() || room.has(place)).then_some(own)
    }

    /// Somebody pulls: at what is chosen, at something that can be moved, at a view, or beside everything. Beside the
    /// parts of a view, among its dimensions, it is a frame, and with Ctrl it is one everywhere.
    fn take_hold(
        &mut self,
        sheet: &DrawnSheet,
        paper: Paper,
        (from, is_frame): (Pos2, bool),
        acts: &mut Vec<Act>,
    ) {
        self.looks += 1;
        let point = self
            .handle_at(paper, from)
            .map(|index| Hand::Point { index });
        let edge = || self.edge_at(paper, from).map(|side| Hand::Edge { side });
        if let Some(hand) = point.or_else(edge) {
            self.click = None;
            self.hand = Some(hand);
            return;
        }
        let place = paper.back(from);
        let hit = self.index.hit(sheet, place, paper.length(REACH));
        let around = hit.or_else(|| self.index.around(sheet, place));
        let is_chosen = |index: &usize| self.is_chosen(*index);
        let can_move = |index: &usize| {
            let thing = sheet.things.get(*index);
            thing.is_some_and(|thing| thing.can_move)
        };
        let mut ways = around
            .into_iter()
            .flat_map(|at| hit::outwards(&sheet.things, at));
        let held = ways.find(is_chosen);
        let own = hit.filter(can_move);
        let own = own.or_else(|| self.view_held(sheet, place, hit).filter(|_| !is_frame));
        let hand = match (held, own) {
            (Some(own), _) if can_move(&own) => Hand::Things { own, from },
            (_, Some(own)) => {
                let key = sheet.things.get(own).map(|thing| vec![thing.key.clone()]);
                let group = tools_groups::with_group(sheet, own);
                self.choose(group.or(key).unwrap_or_default());
                Hand::Things { own, from }
            }
            (Some(_), None) if hit.is_some() && !is_frame => {
                acts.push(Act::Say(STAYS.into()));
                Hand::Nothing
            }
            _ => Hand::Frame { from },
        };
        self.click = None;
        self.hand = Some(hand);
    }

    fn take_framed(
        &mut self,
        sheet: &DrawnSheet,
        paper: Paper,
        [from, to]: [Pos2; 2],
        modifiers: Modifiers,
    ) {
        let frame = Box2::between(paper.back(from), paper.back(to));
        let framed = self.index.framed(sheet, frame, to.x < from.x);
        let keys = framed
            .into_iter()
            .filter_map(|index| sheet.things.get(index));
        let keys = keys.map(|thing| thing.key.clone());
        let mut chosen = if modifiers.command {
            self.chosen.clone()
        } else {
            Vec::new()
        };
        let known: HashSet<String> = chosen.iter().cloned().collect();
        chosen.extend(keys.filter(|key| !known.contains(key)));
        Self::whole_groups(sheet, &mut chosen);
        self.choose(chosen);
    }

    /// How far the things in the hand have gone, and at what they have caught.
    fn carried(&mut self, ui: &Ui, sheet: &DrawnSheet, paper: Paper) -> Carried {
        let Some(Hand::Things { own, from }) = self.hand else {
            return Carried::default();
        };
        let Some(at) = ui.input(|input| input.pointer.latest_pos()) else {
            return Carried::default();
        };
        let modifiers = ui.input(|input| input.modifiers);
        let looks = self.all_looks(sheet);
        let look = paint::look_of(&looks, u32::try_from(own).ok());
        let freedom = look.carried.unwrap_or(Freedom::Anywhere);
        let is_same = self.movable().all(|thing| Freedom::of(thing) == freedom);
        let mut way = at - from;
        let mut stays = None;
        if let (Freedom::Along(_), true) = (freedom, is_same) {
            let [right, up] = freedom.take([f64::from(way.x), f64::from(-way.y)]);
            let is_across = way.length() > 4.0 * LEVEL;
            way = vec2(single(right), -single(up));
            stays = (is_across && way.length() < LEVEL).then(|| freedom.says());
        } else {
            let is_level = way.y.abs() <= way.x.abs();
            let is_nearly = !modifiers.alt && way.x.abs().min(way.y.abs()) < LEVEL;
            if modifiers.shift || is_nearly {
                if is_level {
                    way.y = 0.0;
                } else {
                    way.x = 0.0;
                }
            }
        }
        let is_torn = self.hold_in_line(&mut way);
        let raw = [
            f64::from(way.x / paper.zoom),
            f64::from(-way.y / paper.zoom),
        ];
        // A tenth of a millimetre is finer than a pen, and nobody wants to read more digits.
        let mut by = raw.map(|way| (way * 10.0).round() / 10.0 + 0.0);
        let mut lines = [None; 2];
        let thing = sheet.things.get(own).filter(|_| !modifiers.alt);
        if let Some(thing) = thing {
            let taken: Vec<bool> = looks.iter().map(|look| look.carried.is_some()).collect();
            let goes = freedom.take(raw);
            let room = Box2::of(thing).moved(look.shift).moved(goes);
            let caught = hit::catch(sheet, own, room, &taken, paper.length(REACH_OF_CATCH));
            for (axis, caught) in [caught.right, caught.up].into_iter().enumerate() {
                if let Some((further, line)) = caught
                    && let Some(goes) = goes.get(axis).filter(|goes| **goes != 0.0)
                    && let (Some(by), Some(shown)) = (by.get_mut(axis), lines.get_mut(axis))
                {
                    *by = ((goes + further) * 1000.0).round() / 1000.0;
                    *shown = Some(line);
                }
            }
        }
        Carried {
            by,
            stays,
            lines,
            is_torn,
        }
    }

    /// Frames around what is under the pointer and what is chosen, the frame that is pulled, and where something
    /// catches.
    fn marks(
        &self,
        ui: &Ui,
        painter: &egui::Painter,
        frame: &Frame<'_>,
        carried: &Carried,
        response: &Response,
    ) {
        let mark = Theme::LIGHT.selection_mark;
        let (sheet, paper) = (frame.sheet, frame.paper);
        let room = |index: usize| {
            let look = frame.looks.0.get(index).copied().unwrap_or_default();
            let way = look.carried.map_or(Vec2::ZERO, |own| frame.way(own));
            let thing = sheet.things.get(index)?;
            let room = paper.rect(Box2::of(thing).moved(look.shift));
            Some(room.translate(way).expand(3.0))
        };
        for index in &self.chosen_at {
            if let (Some(thing), Some(room)) = (sheet.things.get(*index), room(*index)) {
                if thing.is_hidden {
                    // It can only be found by its place.
                    let edge = Stroke::new(stroke::LINE, mark);
                    let corners = [
                        room.left_top(),
                        room.right_top(),
                        room.right_bottom(),
                        room.left_bottom(),
                        room.left_top(),
                    ];
                    painter.extend(Shape::dashed_line(&corners, edge, 5.0, 4.0));
                } else {
                    let edge = Stroke::new(stroke::LINE, mark);
                    painter.rect_stroke(room, 1, edge, StrokeKind::Outside);
                    painter.rect_filled(room, 1, mark.gamma_multiply(0.07));
                }
            }
        }
        let [x, y] = carried.lines;
        let line = Stroke::new(stroke::LINE, mark.gamma_multiply(0.8));
        if let Some(x) = x {
            painter.vline(paper.at([x, 0.0]).x, frame.seen.y_range(), line);
        }
        if let Some(y) = y {
            painter.hline(frame.seen.x_range(), paper.at([0.0, y]).y, line);
        }
        if self.tool.is_some() || self.takes_points() {
            return;
        }
        let at = ui.input(|input| input.pointer.latest_pos());
        match (self.hand, at) {
            (Some(Hand::Frame { from }), Some(to)) => {
                let pulled = Rect::from_two_pos(from, to);
                painter.rect_filled(pulled, 0, mark.gamma_multiply(0.10));
                let edge = Stroke::new(stroke::LINE, mark);
                if to.x < from.x {
                    let corners = [
                        pulled.left_top(),
                        pulled.right_top(),
                        pulled.right_bottom(),
                        pulled.left_bottom(),
                        pulled.left_top(),
                    ];
                    painter.extend(Shape::dashed_line(&corners, edge, 6.0, 4.0));
                } else {
                    painter.rect_stroke(pulled, 0, edge, StrokeKind::Inside);
                }
            }
            (None, _) => {
                let at = response.hover_pos();
                let Some(at) = at.filter(|_| !response.dragged()) else {
                    return;
                };
                let hit = self.hit(sheet, paper, at);
                let hit = hit.filter(|hit| !self.is_chosen(*hit));
                if let Some(room) = hit.and_then(room) {
                    let edge = Stroke::new(stroke::LINE, mark.gamma_multiply(0.45));
                    painter.rect_stroke(room, 1, edge, StrokeKind::Outside);
                }
                if let Some((kind, place)) = self.caught {
                    sign(painter, kind, paper.at(place), Stroke::new(1.5, mark));
                }
            }
            _ => {}
        }
    }

    /// What there is to say about the plan: that it is worked on, and in one line what is wrong with it.
    /// `tools` is how wide the tools at the right end of the row are.
    fn words(&mut self, ui: &mut Ui, whole: Rect, tools: f32, around: Around<'_>) {
        let Around { theme, language } = around;
        if self.state.is_working {
            let ink = theme.ink_quiet;
            let words = WORKING.get(language).to_owned();
            let words = ui.painter().layout_no_wrap(words, theme::small(), ink);
            let room = words.size() + vec2(2.0 * space::M, space::M);
            let corner = whole.right_bottom() - vec2(space::M, space::M);
            let place = Rect::from_min_size(corner - room, room);
            ui.painter()
                .rect_filled(place, widgets::CORNER, theme.panel);
            let at = place.center() - words.size() / 2.0;
            ui.painter().galley(at, words, ink);
        }
        let Some(sheet) = &self.state.sheet else {
            return;
        };
        let says: Vec<(bool, &Message)> = (self.state.refused.iter().map(|why| (true, why)))
            .chain(sheet.notices.iter().map(|note| (false, note)))
            .collect();
        let Some((is_wrong, first)) = says.first() else {
            self.is_list_open = false;
            return;
        };
        let row = Rect::from_min_size(whole.min, vec2(whole.width() - tools, size::ROW));
        let response = ui.interact(row, ui.scope_id().with("notes"), Sense::click());
        let painter = ui.painter_at(whole);
        let fill = if response.hovered() {
            theme.raised
        } else {
            theme.panel
        };
        painter.rect_filled(row, 0, fill);
        painter.hline(row.x_range(), row.bottom(), Stroke::new(1.0, theme.line));
        let ink = if *is_wrong { theme.error } else { theme.ink };
        let count = says.len().to_string();
        let right = row.shrink2(vec2(space::L, 0.0));
        let (align, font) = (Align2::RIGHT_CENTER, theme::small());
        let quiet = theme.ink_quiet;
        let counted = widgets::text_in(&painter, right, align, &count, font, quiet);
        let square = Rect::from_center_size(
            pos2(row.left() + space::L + 8.0, row.center().y),
            Vec2::splat(16.0),
        );
        let icon = if *is_wrong { Icon::Error } else { Icon::Remark };
        icons::paint(&painter, square, icon, ink);
        let left = square.right() + space::M;
        let words = if self.is_list_open {
            NOTICES.get(language)
        } else {
            first.get(language)
        };
        let room = (counted.left() - space::L - left).max(0.0);
        let line = widgets::cut_text(&painter, words, theme::body(), ink, room);
        painter.galley(pos2(left, row.center().y - line.size().y / 2.0), line, ink);
        let label = format!(
            "{} ({count}): {}",
            NOTICES.get(language),
            first.get(language)
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
        if self.is_list_open {
            let room = whole.with_min_y(row.bottom() + 1.0);
            // It takes the clicks and the wheel, which the paper below it would get otherwise.
            let builder = egui::UiBuilder::new()
                .id_salt("all notes")
                .max_rect(room)
                .sense(Sense::click_and_drag());
            let margin = egui::Margin {
                left: 0,
                right: 0,
                top: 0,
                bottom: 6,
            };
            ui.scope_builder(builder, |ui| {
                ui.set_clip_rect(room);
                let frame = egui::Frame::new().fill(theme.panel).inner_margin(margin);
                frame.show(ui, |ui| {
                    let list = egui::ScrollArea::vertical()
                        .id_salt("list of notes")
                        .max_height((room.height() * 0.6).max(size::ROW))
                        .auto_shrink([false, true]);
                    list.show(ui, |ui| {
                        for (is_wrong, note) in &says {
                            let ink = if *is_wrong { theme.error } else { theme.ink };
                            let words = egui::RichText::new(note.get(language));
                            let words = words.font(theme::body()).color(ink);
                            ui.horizontal_top(|ui| {
                                if *is_wrong {
                                    let place = pos2(square.left(), ui.cursor().top());
                                    let sign = Rect::from_min_size(place, square.size());
                                    icons::paint(ui.painter(), sign, Icon::Error, ink);
                                }
                                ui.add_space(left - whole.left());
                                ui.add(egui::Label::new(words).selectable(false).wrap());
                            });
                        }
                    });
                });
            });
        }
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.is_list_open = !self.is_list_open;
        }
    }
}

/// How far things in the hand have gone.
#[derive(Debug, Clone, Copy, Default)]
struct Carried {
    /// In millimetres, as the command will say it.
    by: Place,
    /// Why they stay, although the hand has gone far.
    stays: Option<Text>,
    /// Where the lines stand at which they have caught, from the left and from below.
    lines: [Option<f64>; 2],
    /// A view has left the line in which it stands with others.
    is_torn: bool,
}

fn is_paper(sheet: &DrawnSheet) -> bool {
    let mut sides = sheet.size.iter();
    sides.all(|side| side.is_finite() && *side > 0.0)
}

/// The table that the paper lies on.
fn ground(theme: &Theme) -> egui::Color32 {
    theme.viewport_bottom
}

fn shadow(theme: &Theme) -> egui::Color32 {
    let strength = match theme.shade {
        theme::Shade::Dark => 110,
        theme::Shade::Light => 50,
    };
    egui::Color32::from_black_alpha(strength)
}

/// The same signs as in the model.
fn sign(painter: &egui::Painter, kind: points::Kind, at: Pos2, stroke: Stroke) {
    let line = |points: &[[f32; 2]]| {
        let points = points.iter().map(|[x, y]| at + vec2(*x, *y)).collect();
        painter.add(Shape::line(points, stroke));
    };
    match kind {
        points::Kind::End => line(&[
            [-5.0, -5.0],
            [5.0, -5.0],
            [5.0, 5.0],
            [-5.0, 5.0],
            [-5.0, -5.0],
        ]),
        points::Kind::Middle => line(&[[0.0, -6.0], [6.0, 5.0], [-6.0, 5.0], [0.0, -6.0]]),
        points::Kind::Crossing => {
            line(&[[-5.0, -5.0], [5.0, 5.0]]);
            line(&[[-5.0, 5.0], [5.0, -5.0]]);
        }
        points::Kind::Foot => {
            painter.circle_stroke(at, 4.5, stroke);
        }
        points::Kind::Centre => {
            painter.circle_stroke(at, 6.0, stroke);
            line(&[[-9.0, 0.0], [9.0, 0.0]]);
            line(&[[0.0, -9.0], [0.0, 9.0]]);
        }
    }
}
