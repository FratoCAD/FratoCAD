//! Points that are clicked on the paper: for the commands that put dimensions on a plan, for one more or one less place
//! of a chain, and those of a dimension that is pulled to another place.
//!
//! No measure is worked out here that stays. The commands get points of the model, and what they make of them comes
//! back with the sheet.

use std::collections::HashSet;

use egui::{CursorIcon, PointerButton, Pos2, Rect, Response, StrokeKind, Ui, Vec2};
use frato_command::{CommandHost, DrawnNumber, DrawnSheet, DrawnView, Language, Message, Text};
use serde_json::{Value, json};

use super::dimension_sketch::{Sketch, So};
use super::dimension_values::Row;
use super::tools_own::{is_drawn, on_grid, sheet_view};
use super::{Act, Board, Hand, LEVEL, Paper, Place, Pointer, REACH_OF_POINTS, hit, points, sign};
use crate::format;
use crate::input::vector;
use crate::prompt::Request;
use crate::theme::{self, Theme, stroke};

const CLICK_VIEW: Text = Text::new(
    "Click into a view of the plan.",
    "Klick in eine Ansicht des Plans.",
);
const ADDS: Text = Text::new(
    "Click each place that the chain is to measure as well. A click on a white square takes this place out, on a circle it brings it back. Esc ends it.",
    "Klick jede Stelle an, die die Maßkette zusätzlich messen soll. Ein Klick auf ein weißes Quadrat nimmt diese Stelle heraus, auf einen Kreis holt sie zurück. Esc beendet.",
);
const DROPS: Text = Text::new(
    "Click each place of the chain that goes, best on its white square. Esc ends it.",
    "Klick jede Stelle der Maßkette an, die wegfällt, am besten auf ihr weißes Quadrat. Esc beendet.",
);
/// What is said beside the pointer when the edge of an opening is caught.
const OPENING: Text = Text::new("Opening", "Öffnung");
const NO_PLACE: Text = Text::new(
    "The chain has no place here, so none is taken out. Click one of its white squares.",
    "Hier hat die Maßkette keine Stelle, deshalb fällt keine weg. Klick auf eines ihrer weißen Quadrate.",
);
const OUT_OF_DATE: Text = Text::new(
    "The plan is just being redrawn. Click again in a moment.",
    "Der Plan wird gerade neu gezeichnet. Klick gleich noch einmal.",
);
/// So far beside its view a point can still belong to it, in mm on the paper: a wide joint, or the end of a line.
const BESIDE: f64 = 10.0;
/// Half the side of the square on a point that can be pulled, and how near to it is on it.
const HANDLE: f32 = 3.5;
const ON_HANDLE: f32 = 6.0;

/// What the running command asks for on the plan.
#[derive(Debug, Clone)]
pub(crate) struct Asked {
    pub command: &'static str,
    /// The parameter that the next click answers.
    pub name: &'static str,
    /// The answers so far.
    pub params: Value,
}

impl Asked {
    /// The points so far, in the model.
    fn points(&self) -> impl Iterator<Item = [f64; 3]> {
        let list = self.params.get("points").and_then(Value::as_array);
        let all = list.into_iter().flatten().chain(self.params.get("at"));
        all.filter_map(vector).map(|at| at.to_array())
    }

    /// Whether the next click is a point, and not something to choose.
    fn is_point(&self) -> bool {
        self.name != TEXT
    }
}

/// The parameter that is answered by writing on the paper.
const TEXT: &str = "text";

/// Points for a command that is running.
#[derive(Default)]
pub(super) struct Asking {
    now: Option<Asked>,
    /// The view of the first click. The others count in it as well, wherever they are.
    view: Option<String>,
    clicked: Vec<[f64; 3]>,
    /// Those of them that lie on nothing.
    loose: Vec<[f64; 3]>,
}

impl Asking {
    /// The key of the view of the first click, which is empty for the sheet.
    pub fn view(&self) -> Option<&str> {
        self.view.as_deref()
    }
}

/// Places of a chain that are added or taken out one after the other. Who adds some can take out what the chain has as
/// well, by a click on the chain itself.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Places {
    pub chain: String,
    pub drops: bool,
}

/// Where the pointer aims at.
struct Aim {
    at: Place,
    kind: Option<points::Kind>,
    /// It is the edge of an opening in a wall.
    is_of_opening: bool,
    /// Of the sheet itself without a key.
    view: DrawnView,
    /// Why a click there is not taken.
    refused: Option<Message>,
}

/// Why a point does not belong to the view that all others of a dimension lie in, if it does not.
fn beside(sheet: &DrawnSheet, view: &DrawnView, at: Place) -> Option<Message> {
    let room = hit::Box2 {
        low: view.low,
        high: view.high,
    };
    if room.wider(5.0).has(at) {
        return None;
    }
    let other = points::view_at(sheet, at).filter(|other| other.key != view.key);
    let own = &view.name;
    match other {
        Some(DrawnView { name, .. }) => Some(Message::new(
            format!(
                "This lies in “{name}”, but the dimension belongs to “{own}”. All its points lie in one view."
            ),
            format!(
                "Das liegt in „{name}“, das Maß gehört aber zu „{own}“. Alle Punkte eines Maßes liegen in einer Ansicht."
            ),
        )),
        None if !room.wider(BESIDE).has(at) => Some(Message::new(
            format!("This lies beside “{own}”. Click into this view."),
            format!("Das liegt neben „{own}“. Klick in diese Ansicht."),
        )),
        None => None,
    }
}

/// The view that a thing stands in.
fn view_of<'a>(sheet: &'a DrawnSheet, key: &str) -> Option<&'a DrawnView> {
    let at = sheet.things.iter().position(|thing| thing.key == key)?;
    hit::outwards(&sheet.things, at).find_map(|at| {
        let own = sheet.things.get(at)?;
        sheet.views.iter().find(|view| view.key == own.key)
    })
}

impl Board {
    /// What the running command asks for, or nothing. It is said in every frame.
    /// `typed` is what stands in the command line for it.
    pub fn ask(&mut self, asked: Option<Asked>, typed: &str) {
        let Some(asked) = asked else {
            self.asking.now = None;
            self.end_new_text();
            return;
        };
        let has_point = |own: &Value| own.is_array();
        let answers = asked.params.as_object();
        if !answers.is_some_and(|answers| answers.values().any(has_point)) {
            // It has just begun.
            self.asking = Asking::default();
        }
        let now = self.asking.now.as_ref();
        if now.is_none_or(|now| now.command != asked.command) {
            // The command that somebody has just begun takes the clicks. A tool that is taken after that goes first.
            self.tool = None;
        }
        self.places = None;
        if asked.is_point() {
            self.end_new_text();
        } else {
            self.write(&asked, typed);
        }
        self.asking.now = Some(asked);
    }

    /// Whether the points of a line end where they began: then its last side is drawn as well.
    pub fn is_closed(&self, params: &Value) -> bool {
        let list = params.get("points").and_then(Value::as_array);
        let ends = self.asking.clicked.first().zip(self.asking.clicked.last());
        let near = |(one, other): (&[f64; 3], &[f64; 3])| {
            let mut both = one.iter().zip(other);
            both.all(|(one, other)| (one - other).abs() < frato_geom::POINT_TOLERANCE)
        };
        list.is_some_and(|list| list.len() > 2)
            && self.asking.clicked.len() > 3
            && ends.is_some_and(near)
    }

    /// The point of the model that a click means now, for lengths that are typed towards it.
    pub fn aimed_at(&self) -> Option<[f64; 3]> {
        self.asking.now.as_ref().filter(|asked| asked.is_point())?;
        self.aimed_at
    }

    /// The view that a command is about, if one of its points was clicked there.
    pub fn view_for(&self, params: &Value) -> Option<&str> {
        let view = self.asking.view.as_deref()?;
        let is_clicked = |own: &Value| {
            let mut clicked = self.asking.clicked.iter();
            clicked.any(|at| *own == json!(at))
        };
        let mut values = params.as_object()?.values();
        let is_there = values.any(|own| {
            let mut inside = own.as_array().into_iter().flatten();
            is_clicked(own) || inside.any(is_clicked)
        });
        is_there.then_some(view)
    }

    /// Lets the next clicks add places to the chain that is chosen, or take some out. False if none is.
    pub fn change_places(&mut self, drops: bool) -> bool {
        let chain = self.about.rows.first().filter(|row| row.is_chain());
        let chain = chain.filter(|row| self.meant() == [row.key.as_str()]);
        self.places = chain.map(|row| Places {
            chain: row.key.clone(),
            drops,
        });
        self.places.is_some()
    }

    /// What a click means now, if it is not the usual.
    pub fn hint(&self) -> Option<Text> {
        let places = self.places.as_ref()?;
        Some(if places.drops { DROPS } else { ADDS })
    }

    /// Whether clicks are points and choose nothing.
    pub(super) fn takes_points(&self) -> bool {
        self.asking.now.as_ref().is_some_and(Asked::is_point) || self.places.is_some()
    }

    /// Whether the next click says where the line of a dimension goes. That can be anywhere.
    fn puts_line(&self) -> bool {
        let asked = self.asking.now.as_ref();
        self.hand.is_none() && asked.is_some_and(|asked| asked.name == "through")
    }

    /// Whether the point that is meant can hang on a part. Of what is drawn only the tip of a note does.
    fn wants_part(&self) -> bool {
        match (self.hand, &self.asking.now) {
            (Some(Hand::Point { .. }), _) => !self.handles().is_some_and(Row::is_drawn),
            (_, Some(asked)) => !is_drawn(asked.command) || asked.command == "drawing.note",
            _ => true,
        }
    }

    /// The place of the chain that is changed which is meant by a click on the chain itself: one that it has, or one
    /// that was taken out of it.
    fn on_chain(&self, sheet: &DrawnSheet, paper: Paper, at: Pos2) -> Option<Aim> {
        let chain = &self.places.as_ref()?.chain;
        Some(Aim {
            at: self.place_near(paper, at)?.0,
            kind: Some(points::Kind::End),
            is_of_opening: false,
            view: view_of(sheet, chain)?.clone(),
            refused: None,
        })
    }

    /// Such a place, and whether the chain has it now.
    fn place_near(&self, paper: Paper, at: Pos2) -> Option<(Place, bool)> {
        let places = self.places.as_ref().filter(|_| self.hand.is_none())?;
        let row = self.about.rows.iter().find(|row| row.key == places.chain)?;
        let has = row.points.iter().map(|own| (*own, true));
        let had = row.dropped.iter().map(|own| (*own, false));
        let known = has.chain(had.filter(|_| !places.drops));
        let away = known.map(|own| (paper.at(own.0).distance(at), own));
        let near = away.min_by(|one, other| one.0.total_cmp(&other.0));
        near.filter(|(away, _)| *away <= REACH_OF_POINTS)
            .map(|(_, own)| own)
    }

    /// The point under the pointer. `None` beside all views if none is meant yet.
    fn aim(&self, ui: &Ui, sheet: &DrawnSheet, paper: Paper, at: Pos2) -> Option<Aim> {
        if let Some(own) = self.on_chain(sheet, paper, at) {
            return Some(own);
        }
        let raw = paper.back(at);
        let is_line = self.puts_line();
        let asked = self.asking.now.as_ref().filter(|_| self.hand.is_none());
        let is_drawing = match self.hand {
            Some(Hand::Point { .. }) => self.handles().is_some_and(Row::is_drawn),
            _ => asked.is_some_and(|asked| is_drawn(asked.command)),
        };
        let on = asked.and_then(|asked| asked.params.get("on")?.as_str());
        let is_free = is_line || ui.input(|input| input.modifiers.alt);
        let reach = if is_free { 0.0 } else { REACH_OF_POINTS };
        let reach = paper.length(reach);
        let found = if is_drawing {
            points::nearest_drawn(sheet, raw, reach)
        } else {
            points::nearest(sheet, raw, reach)
        };
        let of_chain = self.places.as_ref().map(|places| places.chain.as_str());
        let known = match (self.hand, of_chain, &self.asking.view) {
            (Some(Hand::Point { .. }), _, _) => {
                let known = view_of(sheet, &self.handles()?.key).cloned();
                known.or_else(|| is_drawing.then(|| sheet_view(sheet)))
            }
            (_, Some(chain), _) => view_of(sheet, chain).cloned(),
            (_, None, Some(view)) if view.is_empty() => Some(sheet_view(sheet)),
            (_, None, Some(view)) => sheet.views.iter().find(|own| own.key == *view).cloned(),
            _ if on == Some("sheet") => Some(sheet_view(sheet)),
            _ => None,
        };
        let is_known = known.is_some();
        let known = known.or_else(|| found.view.cloned());
        // Beside all views it is the sheet that somebody draws on.
        let view =
            known.or_else(|| (is_drawing && on != Some("view")).then(|| sheet_view(sheet)))?;
        if !is_drawing {
            let is_here = !is_free && found.view.is_some_and(|own| own.key == view.key);
            let is_bound = is_known && !is_line;
            let is_drop = self.hand.is_none() && self.places.as_ref().is_some_and(|own| own.drops);
            let beside = || {
                let beside = beside(sheet, &view, raw)?;
                Some(if is_drop { NO_PLACE.into() } else { beside })
            };
            return Some(Aim {
                at: if is_here { found.at } else { raw },
                kind: found.kind.filter(|_| is_here),
                is_of_opening: found.is_of_opening && is_here,
                refused: is_bound.then(beside).flatten(),
                view,
            });
        }
        let points = asked.into_iter().flat_map(Asked::points);
        let points: Vec<Place> = points.map(|at| view.to_paper(at)).collect();
        let near = points.iter().filter(|_| is_known && !is_free).find(|own| {
            let ([x, y], [own_x, own_y]) = (raw, **own);
            (own_x - x).hypot(own_y - y) <= reach
        });
        let (at, kind) = match (near, found.kind) {
            _ if is_free => (raw, None),
            (Some(own), _) => (*own, Some(points::Kind::End)),
            (None, Some(kind)) => (found.at, Some(kind)),
            (None, None) => {
                let from = points.last().copied();
                (on_grid(&view, raw, from, paper.length(LEVEL)), None)
            }
        };
        Some(Aim {
            at,
            kind,
            is_of_opening: false,
            view,
            refused: None,
        })
    }

    /// Where a line or a shape that is pulled open with the pressed button gets a point: its first one where the button
    /// went down, and the next one where it is let go of.
    fn pulled_at(&self, ui: &Ui, response: &Response) -> Option<Pos2> {
        let primary = PointerButton::Primary;
        let asked = self.asking.now.as_ref()?;
        if self.hand.is_some() || !matches!(asked.command, "drawing.line" | "drawing.shape") {
            return None;
        }
        let is_begun = asked.points().next().is_some();
        if response.drag_started_by(primary) && !is_begun {
            return ui.input(|input| input.pointer.press_origin());
        }
        let is_let_go = response.drag_stopped_by(primary) && is_begun;
        is_let_go.then(|| response.interact_pointer_pos()).flatten()
    }

    /// The pointer while clicks are points or a point is in the hand.
    pub(super) fn take_points(
        &mut self,
        ui: &Ui,
        host: &mut dyn CommandHost,
        (sheet, paper): (&DrawnSheet, Paper),
        response: &Response,
        acts: &mut Vec<Act>,
    ) {
        let pulled = self.pulled_at(ui, response);
        let at = pulled.or(response.hover_pos());
        let at = at.or(response.interact_pointer_pos());
        let aim = at.and_then(|at| self.aim(ui, sheet, paper, at));
        let is_refused = aim.as_ref().is_some_and(|aim| aim.refused.is_some());
        // A place that nothing catches can still lie on a part.
        let is_drop = self.places.as_ref().is_some_and(|places| places.drops);
        self.is_loose = !is_refused && !is_drop && !self.puts_line() && self.wants_part();
        self.is_loose &= aim.as_ref().is_some_and(|aim| {
            let mut part = || host.drawing_part_at(self.open?, aim.at);
            aim.kind.is_none() && !aim.view.key.is_empty() && part().is_none()
        });
        if is_refused {
            self.caught = None;
        } else if let Some(aim) = &aim {
            self.caught = aim.kind.map(|kind| (kind, aim.at));
            let is_new = self.named.as_ref().is_none_or(|(at, _)| *at != aim.at);
            if self.caught.is_some() && is_new {
                let name = if aim.is_of_opening {
                    Some(OPENING.into())
                } else {
                    let name = self
                        .open
                        .and_then(|open| host.drawing_name_at(open, aim.at));
                    name.map(|name| Message::new(name.clone(), name))
                };
                self.named = Some((aim.at, name));
            }
            self.aimed = Some(aim.at);
            let point = points::Point {
                at: aim.at,
                kind: aim.kind,
                is_of_opening: aim.is_of_opening,
                view: Some(&aim.view),
                world: Some(aim.view.to_world(aim.at)),
            };
            self.aimed_at = point.world;
            self.pointer = Some(Pointer {
                view: aim.view.name.clone(),
                scale: aim.view.scale,
                coordinates: points::coordinates(&point),
            });
        }
        ui.set_cursor_icon(if is_refused {
            CursorIcon::NotAllowed
        } else {
            CursorIcon::Crosshair
        });
        if !response.clicked_by(PointerButton::Primary) && pulled.is_none() {
            return;
        }
        self.is_answer = true;
        // The next click on a thing is a first one again.
        self.click = None;
        // The second click of two at the same place is the end of a line, and no point of its own.
        let asked = self
            .asking
            .now
            .as_ref()
            .filter(|asked| is_drawn(asked.command));
        if let Some(asked) = asked.filter(|_| response.double_clicked_by(PointerButton::Primary)) {
            let least = match asked.command {
                "drawing.line" => 2,
                "drawing.area" => 3,
                _ => usize::MAX,
            };
            if asked.points().count() >= least {
                acts.push(Act::End);
                return;
            }
        }
        let Some(aim) = aim else {
            acts.push(Act::Say(CLICK_VIEW.into()));
            return;
        };
        if self.state.is_working {
            acts.push(Act::Say(OUT_OF_DATE.into()));
            return;
        }
        if let Some(refused) = aim.refused {
            acts.push(Act::Say(refused));
            return;
        }
        let world = aim.view.to_world(aim.at);
        if let Some(places) = &self.places {
            let near = at.and_then(|at| self.place_near(paper, at));
            let is_drop = places.drops || near.is_some_and(|(_, has)| has);
            let name = if is_drop { "drop" } else { "add" };
            let params = json!({ "drawing": self.open, "chain": places.chain, name: [world] });
            acts.push(Act::Run(Request {
                id: "drawing.chain",
                params,
            }));
            return;
        }
        self.asking.view = Some(aim.view.key.clone());
        self.asking.clicked.push(world);
        if self.is_loose {
            self.asking.loose.push(world);
        }
        acts.push(Act::Point(world));
    }

    /// The keys of what is chosen, with the line of dimensions in the place of one of its numbers: who clicks a number
    /// means the dimension.
    pub fn meant(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let meant = self.chosen_things().map(|thing| {
            let around = thing.within.and_then(|at| usize::try_from(at).ok());
            let around = around.and_then(|at| self.things().get(at));
            // What lies in nothing is a view.
            let line = around.filter(|around| around.within.is_some() || Self::is_own(&around.key));
            &line.unwrap_or(thing).key
        });
        meant.filter(|key| seen.insert(*key)).cloned().collect()
    }

    /// The dimension whose points can be pulled: one that somebody put there, chosen alone.
    fn handles(&self) -> Option<&Row> {
        let row = self.about.rows.first()?;
        let is_free = row.is_by_hand() && self.moved.by.is_empty() && !self.state.is_working;
        (is_free && self.meant() == [row.key.as_str()]).then_some(row)
    }

    pub(super) fn handle_at(&self, paper: Paper, at: Pos2) -> Option<usize> {
        let points = self.handles()?.points.iter().enumerate();
        let away = points.map(|(index, point)| (paper.at(*point).distance(at), index));
        let near = away.min_by(|one, other| one.0.total_cmp(&other.0));
        near.filter(|near| near.0 <= ON_HANDLE)
            .map(|(_, index)| index)
    }

    /// A point was pulled and let go of.
    pub(super) fn drop_point(
        &self,
        ui: &Ui,
        (sheet, paper): (&DrawnSheet, Paper),
        index: usize,
        to: Pos2,
    ) -> Option<Act> {
        if self.state.is_working {
            return Some(Act::Say(OUT_OF_DATE.into()));
        }
        let aim = self.aim(ui, sheet, paper, to)?;
        let row = self.handles()?;
        let from = paper.at(*row.points.get(index)?);
        if from.distance(to) <= super::REACH {
            return None;
        }
        if let Some(refused) = aim.refused {
            return Some(Act::Say(refused));
        }
        let params = json!({
            "drawing": self.open,
            "things": [row.key],
            "point": index + 1,
            "to": aim.view.to_world(aim.at),
        });
        Some(Act::Run(Request {
            id: "drawing.set",
            params,
        }))
    }

    /// Lines and numbers of what a click would make, and the points that can be pulled.
    pub(super) fn sketch(
        &self,
        painter: &egui::Painter,
        host: &mut dyn CommandHost,
        (sheet, paper): (&DrawnSheet, Paper),
        language: Language,
    ) {
        let mark = Theme::LIGHT.selection_mark;
        let line = egui::Stroke::new(1.5, mark);
        if let Some((kind, at)) = self.caught.filter(|_| self.aimed.is_some()) {
            sign(painter, kind, paper.at(at), line);
            let named = self.named.as_ref().filter(|(own, _)| *own == at);
            if let Some(name) = named.and_then(|(_, name)| name.as_ref()) {
                let place = paper.at(at) + egui::vec2(12.0, -10.0);
                let words =
                    painter.layout_no_wrap(name.get(language).to_owned(), theme::small(), mark);
                let room = egui::Align2::LEFT_BOTTOM.anchor_size(place, words.size());
                painter.rect_filled(room.expand(2.0), 2, egui::Color32::WHITE);
                painter.galley(room.min, words, mark);
            }
        }
        if let Some(at) = self.aimed.filter(|_| self.is_loose) {
            // It hangs on nothing: a hollow diamond, and no sign of something that was caught.
            let [side, up] = [egui::vec2(7.0, 0.0), egui::vec2(0.0, 7.0)];
            let at = paper.at(at);
            let corners = vec![at - up, at + side, at + up, at - side];
            painter.add(egui::Shape::closed_line(corners, line));
        }
        let square = |at: Place, fill: egui::Color32| {
            let square = Rect::from_center_size(paper.at(at), Vec2::splat(2.0 * HANDLE));
            painter.rect_filled(square, 0, fill);
            let edge = egui::Stroke::new(stroke::LINE, mark);
            painter.rect_stroke(square, 0, edge, StrokeKind::Outside);
        };
        if let Some(places) = &self.places {
            let rows = self.about.rows.iter();
            let row = rows.filter(|row| row.key == places.chain);
            for row in row {
                let points = row.points.iter();
                points.for_each(|at| square(*at, egui::Color32::WHITE));
                for at in row.dropped.iter().filter(|_| !places.drops) {
                    painter.circle(paper.at(*at), HANDLE + 1.0, egui::Color32::WHITE, line);
                }
            }
            return;
        }
        if let Some(asked) = &self.asking.now {
            let view = self.asking.view.as_ref();
            let paper_view = sheet_view(sheet);
            let view = view.and_then(|view| match view.as_str() {
                "" => Some(&paper_view),
                view => sheet.views.iter().find(|own| own.key == view),
            });
            let Some(view) = view else {
                return;
            };
            let Some(to) = self.aimed else {
                // Where nothing can be clicked, one still sees what was.
                let clicked = self.asking.clicked.iter();
                clicked.for_each(|own| square(view.to_paper(*own), mark));
                return;
            };
            let mut number = |number: DrawnNumber| {
                let open = self.open.unwrap_or_default();
                let written = host.drawing_number(open, number, &asked.params);
                let (DrawnNumber::Length(value)
                | DrawnNumber::Height(value)
                | DrawnNumber::Round(value)) = number;
                written.unwrap_or_else(|| format::decimal(value, 1, language))
            };
            let sketch = Sketch::of(asked, view, to, (language, &mut number));
            for (points, so) in &sketch.lines {
                let points: Vec<Pos2> = points.iter().map(|at| paper.at(*at)).collect();
                match so {
                    So::Dashed => {
                        let line = egui::Stroke::new(stroke::LINE, mark);
                        painter.extend(egui::Shape::dashed_line(&points, line, 5.0, 4.0));
                    }
                    So::Full => drop(painter.add(egui::Shape::line(points, line))),
                }
            }
            let is_loose = |at: &Place| {
                let mut loose = self.asking.loose.iter().map(|own| view.to_paper(*own));
                loose.any(|own| hit::distance(own, *at, *at) < 1e-6)
            };
            for at in &sketch.points {
                let is_loose = is_loose(at);
                square(*at, if is_loose { egui::Color32::WHITE } else { mark });
            }
            for (at, text) in &sketch.texts {
                let at = paper.at(*at) - egui::vec2(0.0, 3.0);
                let font = theme::strong(theme::text::BODY);
                let words = painter.layout_no_wrap(text.clone(), font, mark);
                let room = egui::Align2::CENTER_BOTTOM.anchor_size(at, words.size());
                painter.rect_filled(room.expand2(egui::vec2(3.0, 0.0)), 2, egui::Color32::WHITE);
                painter.galley(room.min, words, mark);
            }
            return;
        }
        let Some(row) = self.handles() else {
            return;
        };
        for (index, at) in row.points.iter().enumerate() {
            let is_held = self.hand == Some(Hand::Point { index });
            square(*at, if is_held { mark } else { egui::Color32::WHITE });
            if let Some(to) = self.aimed.filter(|_| is_held) {
                let way = [paper.at(*at), paper.at(to)];
                let line = egui::Stroke::new(stroke::LINE, mark);
                painter.extend(egui::Shape::dashed_line(&way, line, 5.0, 4.0));
            }
        }
    }

    /// Finds out what is known of the chosen things, once for each of them and each sheet. Never while that would wait
    /// for a new picture.
    pub(super) fn look_at_chosen(&mut self, host: &mut dyn CommandHost) {
        let (Some(open), Some(sheet)) = (self.open, self.state.sheet.as_ref()) else {
            return;
        };
        if self.state.is_working {
            return;
        }
        let is_there = |chain: &str| {
            let mut things = sheet.things.iter();
            things.any(|thing| thing.key == chain && !thing.is_hidden)
        };
        let sheet = (open, sheet.revision);
        let places = self.places.take().filter(|own| is_there(&own.chain));
        if let Some(places) = places {
            // A number goes with a place beside it. The clicks go on with its chain.
            if !self.meant().contains(&places.chain) {
                self.choose(vec![places.chain.clone()]);
            }
            self.places = Some(places);
        }
        self.about.look(host, sheet, &self.meant());
    }
}
