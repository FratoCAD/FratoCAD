//! Angles in the view: between two edges or faces that are clicked, or at a corner with a point on each leg. What a
//! click means is lit up before it. The numbers come from `measure.angle` and so from the exact solids; here is only
//! what was clicked, and how the result is shown. Specification: `docs/specs/viewport.md`.

use egui::{Align2, FontId, Pos2, Rect, Stroke, pos2, vec2};
use frato_command::{CommandHost, Language, Message, Text};
use frato_geom::{DVec2, DVec3};
use frato_session::Session;
use frato_ui::theme::Theme;
use frato_ui::{Activity, Choice, Progress, Step, place_within};
use frato_viewport::{
    Camera, Hit, ItemId, Scene, SnapKind, SnapKinds, SnapQuery, ViewportState, edge_under,
    face_outline, face_under, light_edge, snap,
};
use serde_json::{Map, Value, json};

use crate::app::reason;

pub const COMMAND: &str = "measure.angle";

/// The names of the two choices in the command bar.
pub const WHAT: &str = "measure";
pub const PLANE: &str = "plane";

/// How near the pointer has to be to a corner and to an edge, in points.
const CORNER: f64 = 7.0;
pub const EDGE: f64 = 9.0;

/// In which plane the angle is looked at.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
enum Plane {
    #[default]
    True,
    /// As the picture shows it, and it follows the picture.
    View,
    /// In the plane of a face that is clicked. Without its normal the next click means that face.
    Face(Option<DVec3>),
    X,
    Y,
    Z,
}

impl Plane {
    const ALL: [(Self, Text); 6] = [
        (Self::True, Text::new("true", "wahr")),
        (Self::View, Text::new("as seen", "wie Ansicht")),
        (Self::Face(None), Text::new("face", "Fläche")),
        (Self::X, Text::new("square to X", "senkrecht zu X")),
        (Self::Y, Text::new("square to Y", "senkrecht zu Y")),
        (Self::Z, Text::new("square to Z", "senkrecht zu Z")),
    ];

    fn number(self) -> usize {
        match self {
            Self::True => 0,
            Self::View => 1,
            Self::Face(_) => 2,
            Self::X => 3,
            Self::Y => 4,
            Self::Z => 5,
        }
    }
}

/// What a click at this place means.
#[derive(Debug, Clone, PartialEq)]
pub enum Meant {
    /// A corner, or a point on a leg.
    Point(DVec3),
    Edge {
        /// None for a construction line.
        element: Option<ItemId>,
        ends: [DVec3; 2],
        near: DVec3,
    },
    Face {
        element: ItemId,
        face: u32,
        near: DVec3,
        outline: Vec<[DVec3; 2]>,
    },
    /// Something round, by its axis.
    Axis {
        element: ItemId,
        ends: [DVec3; 2],
        near: DVec3,
    },
    /// The part is not worked out yet, so it says nothing.
    Unfinished,
}

impl Meant {
    fn near(&self) -> Option<DVec3> {
        match self {
            Self::Point(near)
            | Self::Edge { near, .. }
            | Self::Face { near, .. }
            | Self::Axis { near, .. } => Some(*near),
            Self::Unfinished => None,
        }
    }

    pub fn element(&self) -> Option<ItemId> {
        match self {
            Self::Edge { element, .. } => *element,
            Self::Face { element, .. } | Self::Axis { element, .. } => Some(*element),
            Self::Point(_) | Self::Unfinished => None,
        }
    }

    /// Whether it is this very edge or face.
    fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Edge { element, ends, .. },
                Self::Edge {
                    element: own,
                    ends: others,
                    ..
                },
            ) => element == own && ends == others,
            (
                Self::Face { element, face, .. },
                Self::Face {
                    element: own,
                    face: other,
                    ..
                },
            ) => (element, face) == (own, other),
            _ => false,
        }
    }

    fn name(&self, is_corner: bool) -> Text {
        match self {
            Self::Point(_) if is_corner => Text::new("corner", "Ecke"),
            Self::Point(_) => Text::new("point", "Punkt"),
            Self::Edge { element: None, .. } => Text::new("line", "Linie"),
            Self::Edge { .. } => Text::new("edge", "Kante"),
            Self::Face { .. } => Text::new("face", "Fläche"),
            Self::Axis { .. } => Text::new("axis", "Achse"),
            Self::Unfinished => Text::new("is being worked out", "wird noch berechnet"),
        }
    }

    /// The part of the picture that lights up.
    fn lines(&self) -> &[[DVec3; 2]] {
        match self {
            Self::Edge { ends, .. } | Self::Axis { ends, .. } => std::slice::from_ref(ends),
            Self::Face { outline, .. } => outline,
            Self::Point(_) | Self::Unfinished => &[],
        }
    }
}

/// What `measure.angle` says about two sides or one, or why it says nothing.
type Told = Result<Value, Message>;

/// A face of a part that is asked for its axis, and the axis if it is round.
pub type Round = ((ItemId, u32), Option<[DVec3; 2]>);

/// Measuring angles. It goes on from one to the next until it is ended or a command starts.
#[derive(Debug, Default)]
pub struct Angles {
    is_on: bool,
    plane: Plane,
    /// What was clicked, at most two sides, or a corner and two points.
    picks: Vec<Meant>,
    told: Option<Told>,
    /// The direction `told` was seen along.
    seen: Option<DVec3>,
    /// What lies under the pointer.
    pub hovered: Option<Meant>,
    /// Where the pointer was at the last click, and the camera. Until one of them moves, `hovered` is what was clicked there.
    held: Option<(DVec2, Camera)>,
    /// Where the pointer is now.
    at: Option<(DVec2, Camera)>,
    /// The axis of the round face the pointer was over last, if it is round.
    round: Option<Round>,
}

impl Angles {
    pub fn is_on(&self) -> bool {
        self.is_on
    }

    /// Goes on in the plane that was chosen last, unless that was a face.
    pub fn begin(&mut self) {
        let plane = match self.plane {
            Plane::Face(_) => Plane::True,
            plane => plane,
        };
        *self = Self {
            is_on: true,
            plane,
            ..Self::default()
        };
    }

    /// The model is another now. Measuring itself goes on.
    pub fn forget(&mut self) {
        if self.is_on {
            self.begin();
        }
    }

    /// Ends it. The result for the status line, if there is one.
    pub fn end(&mut self) -> Option<Message> {
        self.is_on = false;
        let value = self.told.take()?.ok()?;
        self.picks.clear();
        let of = |name: &str| value.get(name).and_then(Value::as_f64);
        let (name, number, places, unit) = match of("distance") {
            Some(distance) => (APART, distance, 1, " mm"),
            None => (ANGLE, of("angle")?, 2, "°"),
        };
        let line = |language| {
            let number = decimals(number, places, language);
            format!("{}: {number}{unit}", name.get(language))
        };
        Some(Message::new(
            line(Language::English),
            line(Language::German),
        ))
    }

    fn asks_face(&self) -> bool {
        self.plane == Plane::Face(None)
    }

    fn is_complete(&self) -> bool {
        let wanted = match self.picks.first() {
            Some(Meant::Point(_)) => 3,
            _ => 2,
        };
        self.picks.len() == wanted
    }

    /// Whether something was clicked that is not measured yet and can be taken back.
    fn goes_back(&self) -> bool {
        !self.picks.is_empty() && !self.is_complete()
    }

    pub fn take_back(&mut self, session: &mut Session, camera: &Camera) {
        if self.goes_back() {
            self.picks.pop();
            self.ask(session, camera);
        }
    }

    /// Whether what lies under the pointer begins an angle. What was just clicked keeps the name it had.
    fn is_start(&self) -> bool {
        match self.held {
            Some(_) => self.picks.len() == 1,
            None => self.picks.is_empty() || self.is_complete(),
        }
    }

    /// Whether the next click means a corner or a point, and not only an edge or a face.
    fn takes_points(&self) -> bool {
        let starts = self.picks.is_empty() || self.is_complete();
        !self.asks_face() && (starts || matches!(self.picks.first(), Some(Meant::Point(_))))
    }

    /// Whether a point on a leg is asked for, after its corner.
    fn is_leg(&self) -> bool {
        let has_corner = matches!(self.picks.first(), Some(Meant::Point(_)));
        has_corner && !self.is_complete() && !self.asks_face()
    }

    /// The points that the view marks under the pointer.
    pub fn snap_kinds(&self, usual: SnapKinds) -> SnapKinds {
        if self.is_leg() {
            return usual;
        }
        let corners = [SnapKind::EdgeEnd, SnapKind::CutCorner, SnapKind::Origin];
        let others = SnapKind::PRIORITY.into_iter();
        let others = others.filter(|kind| !corners.contains(kind) || !self.takes_points());
        others.fold(usual, SnapKinds::without)
    }

    /// Finds out what a click at this place would mean.
    pub fn look(
        &mut self,
        session: &mut Session,
        (viewport, scene): (&ViewportState, &Scene),
        pointer: Option<(DVec2, DVec2)>,
    ) {
        let now = pointer.map(|(cursor, _)| (cursor, viewport.camera));
        if self.held.is_some() && self.held == now {
            return;
        }
        self.held = None;
        self.at = now;
        let seen = pointer.and_then(|(cursor, size)| {
            let mut query = SnapQuery::new(cursor, size, EDGE);
            query.kinds = viewport.input.snap_kinds;
            query.aids_behind = false;
            query.respect_occlusion = !viewport.display.see_through(viewport.shading);
            if self.is_leg() {
                let found = viewport.resolved_point();
                return found.map(|found| {
                    if found.unfinished {
                        Meant::Unfinished
                    } else {
                        Meant::Point(found.point)
                    }
                });
            }
            self.meant(session, scene, &viewport.camera, query)
        });
        self.hovered = seen;
    }

    fn meant(
        &mut self,
        session: &mut Session,
        scene: &Scene,
        camera: &Camera,
        query: SnapQuery,
    ) -> Option<Meant> {
        if self.takes_points() {
            let corner = SnapQuery {
                radius_px: CORNER,
                kinds: self.snap_kinds(query.kinds),
                ..query
            };
            if let Some(found) = snap(scene, camera, &corner) {
                return Some(Meant::Point(found.point));
            }
        }
        if let Some(edge) = edge_under(scene, camera, &query).filter(|_| !self.asks_face()) {
            if edge.item.is_some_and(|item| !session.is_built(item)) {
                return Some(Meant::Unfinished);
            }
            return Some(Meant::Edge {
                element: edge.item,
                ends: edge.ends,
                near: edge.point,
            });
        }
        let hit = face_under(scene, camera, &query)?;
        let (element, face, near) = (hit.item, hit.face, hit.point);
        if !session.is_built(element) {
            return Some(Meant::Unfinished);
        }
        let axis = axis_of(session, &hit, &mut self.round);
        Some(match axis.filter(|_| !self.asks_face()) {
            Some(ends) => Meant::Axis {
                element,
                ends,
                near,
            },
            None => Meant::Face {
                element,
                face,
                near,
                outline: face_outline(scene, &hit),
            },
        })
    }

    /// Something in the model may lie elsewhere now.
    pub fn look_again(&mut self) {
        self.round = None;
        self.held = None;
    }

    /// A click on what lies under the pointer.
    pub fn click(&mut self, session: &mut Session, camera: &Camera) {
        let Some(meant) = self.hovered.clone().filter(|meant| meant.near().is_some()) else {
            return;
        };
        if self.asks_face() {
            if let Meant::Face { element, near, .. } = meant {
                let own = json!({"first": near.to_array(), "first_element": element});
                let own = session.execute(COMMAND, &own).ok();
                let normal = own.and_then(|own| vector(own.value.pointer("/first/normal")?));
                self.plane = Plane::Face(normal);
                self.ask(session, camera);
            }
            return;
        }
        self.take(meant, session, camera);
        self.held = self.at;
    }

    /// A point that was typed.
    pub fn type_point(&mut self, point: DVec3, session: &mut Session, camera: &Camera) {
        self.take(Meant::Point(point), session, camera);
    }

    fn take(&mut self, meant: Meant, session: &mut Session, camera: &Camera) {
        if self.is_complete() {
            self.picks.clear();
        }
        if self
            .picks
            .first()
            .is_some_and(|first| first.is_same(&meant))
        {
            let twice = Text::new(
                "That is the same one. Click another",
                "Das ist dieselbe. Klicke eine andere an",
            );
            self.told = Some(Err(twice.into()));
            return;
        }
        self.picks.push(meant);
        self.ask(session, camera);
    }

    pub fn choose_plane(&mut self, number: usize, session: &mut Session, camera: &Camera) {
        if let Some((plane, _)) = Plane::ALL.get(number) {
            self.plane = *plane;
            self.ask(session, camera);
        }
    }

    /// As the picture shows it means the picture of now.
    pub fn follow(&mut self, session: &mut Session, camera: &Camera) {
        if self.is_on && self.plane == Plane::View && self.seen != Some(camera.forward()) {
            self.ask(session, camera);
        }
    }

    /// Asks the command for what is known by now.
    fn ask(&mut self, session: &mut Session, camera: &Camera) {
        self.told = None;
        self.seen = None;
        let names = match self.picks.first() {
            None => return,
            // The slope of one leg alone is no angle.
            Some(Meant::Point(_)) if !self.is_complete() => return,
            Some(Meant::Point(_)) => &["at", "first", "second"][..],
            Some(_) => &["first", "second"][..],
        };
        let mut params = Map::new();
        for (name, pick) in names.iter().zip(&self.picks) {
            let near = pick.near().map(|near| near.to_array());
            params.insert((*name).to_owned(), json!(near));
            if let Some(element) = pick.element() {
                params.insert(format!("{name}_element"), json!(element));
            }
        }
        if self.is_complete() {
            let along = match self.plane {
                Plane::True | Plane::Face(None) => None,
                Plane::View => Some(camera.forward()),
                Plane::Face(normal) => normal,
                Plane::X => Some(DVec3::X),
                Plane::Y => Some(DVec3::Y),
                Plane::Z => Some(DVec3::Z),
            };
            self.seen = along;
            if let Some(along) = along {
                params.insert("direction".to_owned(), json!(along.to_array()));
            }
        }
        let done = session.execute(COMMAND, &Value::Object(params));
        self.told = Some(done.map(|done| done.value).map_err(reason));
    }

    fn hint(&self) -> Message {
        if self.asks_face() {
            return Text::new(
                "Click the face whose plane counts",
                "Die Fläche anklicken, in deren Ebene gemessen wird",
            )
            .into();
        }
        if let Some(Err(message)) = &self.told {
            return message.clone();
        }
        let text = match (self.picks.first(), self.picks.len()) {
            (Some(Meant::Point(_)), 1) => Text::new(
                "Click a point on the first leg. For a way from here, choose “Distance”",
                "Punkt auf dem ersten Schenkel anklicken. Für einen Abstand oben „Abstand“ wählen",
            ),
            (Some(Meant::Point(_)), 2) => Text::new(
                "Click a point on the second leg",
                "Punkt auf dem zweiten Schenkel anklicken",
            ),
            (Some(_), 1) => Text::new(
                "Click the second edge or face",
                "Zweite Kante oder Fläche anklicken",
            ),
            _ => Text::new(
                "Click an edge, a face or a corner",
                "Kante, Fläche oder Ecke anklicken",
            ),
        };
        text.into()
    }

    /// What the command bar shows.
    pub fn activity(&self, language: Language) -> Option<Activity> {
        if !self.is_on {
            return None;
        }
        let blank = |label: Text, progress| Step {
            label,
            value: Message::new("", ""),
            progress,
            copies: None,
        };
        let number = |label: Text, value: &Value, unit: &str, places, progress| {
            let value = value.as_f64()?;
            let said = |language| format!("{}{unit}", decimals(value, places, language));
            Some(Step {
                label,
                value: Message::new(said(Language::English), said(Language::German)),
                progress,
                copies: Some(decimals(value, places, language)),
            })
        };
        let mut steps = Vec::new();
        let told = self.told.as_ref().and_then(|told| told.as_ref().ok());
        if let Some(told) = told {
            let of = |path: &str| told.pointer(path).unwrap_or(&Value::Null);
            if self.is_complete() {
                let rest = Text::new("to 180°", "bis 180°");
                let first = Text::new("Slope 1", "Neigung 1");
                let second = Text::new("Slope 2", "Neigung 2");
                steps.extend(number(ANGLE, of("/angle"), "°", 2, Progress::Result));
                steps.extend(number(APART, of("/distance"), " mm", 1, Progress::Result));
                steps.extend(number(rest, of("/supplement"), "°", 2, Progress::Done));
                steps.extend(number(first, of("/slopes/0"), "°", 2, Progress::Done));
                steps.extend(number(second, of("/slopes/1"), "°", 2, Progress::Done));
            } else {
                let slope = Text::new("Slope", "Neigung");
                let length = Text::new("Length", "Länge");
                let plan = Text::new("In plan to X", "Grundriss zu X");
                steps.extend(number(slope, of("/first/slope"), "°", 2, Progress::Result));
                steps.extend(number(
                    length,
                    of("/first/length"),
                    " mm",
                    1,
                    Progress::Done,
                ));
                steps.extend(number(plan, of("/first/in_plan"), "°", 2, Progress::Done));
            }
        }
        let labels = match self.picks.first() {
            _ if self.asks_face() => &[Text::new("Face", "Fläche")][..],
            Some(Meant::Point(_)) if !self.is_complete() => &[
                Text::new("Corner", "Ecke"),
                Text::new("1st point", "1. Punkt"),
                Text::new("2nd point", "2. Punkt"),
            ],
            _ => &[
                Text::new("1st edge", "1. Kante"),
                Text::new("2nd edge", "2. Kante"),
            ],
        };
        let is_fresh = self.is_complete() || self.asks_face();
        let at = if is_fresh { 0 } else { self.picks.len() };
        for (index, label) in labels.iter().enumerate() {
            let progress = match index.cmp(&at) {
                std::cmp::Ordering::Less => Progress::Done,
                std::cmp::Ordering::Equal => Progress::Now,
                std::cmp::Ordering::Greater => Progress::ToCome,
            };
            steps.push(blank(*label, progress));
        }
        let planes = Choice {
            name: PLANE,
            label: Text::new("Plane", "Ebene"),
            answers: Plane::ALL.iter().map(|(_, name)| *name).collect(),
            on: Some(self.plane.number()),
            folds: true,
        };
        Some(Activity {
            command: COMMAND,
            steps,
            choices: vec![what(true), planes],
            hint: self.hint(),
            takes_points: self.takes_points(),
            goes_back: self.goes_back(),
            from: self.picks.first().and_then(Meant::near),
        })
    }

    /// Lights up what lies under the pointer and what was clicked, and draws the angle over all parts.
    pub fn draw(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        camera: &Camera,
        pointer: Option<Pos2>,
        theme: &Theme,
        language: Language,
    ) {
        if !self.is_on {
            return;
        }
        let painter = ui.painter_at(rect);
        let light = |meant: &Meant| {
            for ends in meant.lines() {
                light(&painter, rect, camera, *ends, theme);
            }
        };
        let place = |point: DVec3| on_screen(camera, rect, point);
        for pick in &self.picks {
            light(pick);
            if let Some(at) = pick.near().and_then(place) {
                painter.circle(at, 4.0, theme.rule, Stroke::new(1.5, theme.rule_ink));
            }
        }
        if let Some(meant) = &self.hovered {
            light(meant);
            if let Some(at) = pointer {
                let name = meant.name(self.is_start()).get(language);
                label(&painter, rect, at + vec2(16.0, 18.0), name, theme);
            }
        }
        if !self.is_complete() {
            return;
        }
        let nears: Vec<DVec3> = self.picks.iter().filter_map(Meant::near).collect();
        let sides = nears.iter().rev().take(2).rev();
        let seen: Vec<Pos2> = sides.clone().copied().filter_map(place).collect();
        let middle = match seen.as_slice() {
            [first, second] => first.lerp(*second, 0.5),
            [only] => *only,
            _ => rect.center(),
        };
        let value = match &self.told {
            Some(Ok(value)) => value,
            // Why there is no number stands at the place of the number.
            Some(Err(message)) => {
                label(&painter, rect, middle, message.get(language), theme);
                return;
            }
            None => return,
        };
        let of = |path: &str| value.pointer(path);
        let drawn = arc_of(value).and_then(|arc| arc.draw(&painter, rect, camera, &nears, theme));
        let angle = of("/angle").and_then(Value::as_f64).unwrap_or_default();
        let mut text = if of("/parallel").is_none() {
            format!("{}°", decimals(angle, 2, language))
        } else if self.seen.is_some() {
            let said = Text::new("parallel in this plane", "in dieser Ebene parallel");
            said.get(language).to_owned()
        } else {
            Text::new("parallel", "parallel").get(language).to_owned()
        };
        if let Some(distance) = of("/distance").and_then(Value::as_f64) {
            let distance = decimals(distance, 1, language);
            text = format!("{text}, {} {distance} mm", APART.get(language));
        }
        // Square across, wherever it was clicked.
        let gap = ["/gap/0", "/gap/1"].map(|end| of(end).and_then(vector).and_then(place));
        if let [Some(from), Some(to)] = gap {
            let line = Stroke::new(2.0, theme.rule_ink);
            painter.extend(egui::Shape::dashed_line(&[from, to], line, 7.0, 5.0));
        }
        label(&painter, rect, drawn.unwrap_or(middle), &text, theme);
    }
}

/// The axis of the face that is hit, if it is round. `known` keeps the answer until another face is asked for.
pub fn axis_of(session: &mut Session, hit: &Hit, known: &mut Option<Round>) -> Option<[DVec3; 2]> {
    let key = (hit.item, hit.face);
    if known.is_none_or(|(known, _)| known != key) {
        if !session.is_built(hit.item) {
            return None;
        }
        let own = json!({"first": hit.point.to_array(), "first_element": hit.item});
        let own = session.execute(COMMAND, &own).ok()?.value;
        let is_axis = own.pointer("/first/kind").and_then(Value::as_str) == Some("axis");
        let ends = own.pointer("/first/ends").filter(|_| is_axis);
        let ends = ends.and_then(|ends| serde_json::from_value(ends.clone()).ok());
        let ends = ends.map(|ends: [[f64; 3]; 2]| ends.map(DVec3::from_array));
        *known = Some((key, ends));
    }
    known.and_then(|(_, axis)| axis)
}

/// Lights up a line: dark on both sides, so that it is seen on wood and on paper alike.
pub fn light(
    painter: &egui::Painter,
    rect: Rect,
    camera: &Camera,
    ends: [DVec3; 2],
    theme: &Theme,
) {
    light_edge(
        painter,
        rect,
        camera,
        ends,
        Stroke::new(5.0, theme.rule_ink),
    );
    light_edge(painter, rect, camera, ends, Stroke::new(3.0, theme.rule));
}

pub const ANGLE: Text = Text::new("Angle", "Winkel");
const APART: Text = Text::new("Distance", "Abstand");

/// The switch between distances and angles.
pub fn what(is_angle: bool) -> Choice {
    Choice {
        name: WHAT,
        label: Text::new("Measure", "Messen"),
        answers: vec![APART, ANGLE],
        on: Some(usize::from(is_angle)),
        folds: false,
    }
}

pub fn vector(value: &Value) -> Option<DVec3> {
    let numbers: [f64; 3] = serde_json::from_value(value.clone()).ok()?;
    Some(DVec3::from_array(numbers))
}

/// `36.87`, in German `36,87`.
pub fn decimals(value: f64, places: usize, language: Language) -> String {
    let text = format!("{value:.places$}");
    let is_nothing = !text.contains(|sign| ('1'..='9').contains(&sign));
    // Without a minus before nothing.
    let text = if is_nothing {
        text.replace('-', "")
    } else {
        text
    };
    match language {
        Language::German => text.replace('.', ","),
        Language::English => text,
    }
}

fn on_screen(camera: &Camera, rect: Rect, point: DVec3) -> Option<Pos2> {
    let size = DVec2::new(f64::from(rect.width()), f64::from(rect.height()));
    let (at, _) = camera.project(point, size)?;
    at.is_finite()
        .then(|| rect.min + vec2(at.x as f32, at.y as f32))
}

/// Text on the yellow of the rule, inside the picture.
fn label(painter: &egui::Painter, rect: Rect, at: Pos2, text: &str, theme: &Theme) {
    let width = (rect.width() - 40.0).clamp(60.0, 320.0);
    let font = FontId::proportional(13.0);
    let text = painter.layout(text.to_owned(), font, theme.on_rule, width);
    let inner = rect.shrink2(vec2(12.0, 8.0) + text.size() / 2.0);
    let place = Align2::LEFT_CENTER.anchor_size(at, text.size());
    let place = Rect::from_center_size(place_within(inner, place.center()), text.size());
    painter.rect_filled(place.expand2(vec2(6.0, 3.0)), 2.0, theme.rule);
    painter.galley(place.min, text, theme.on_rule);
}

/// An angle in the model: its corner and its legs, of length one.
struct Arc {
    at: DVec3,
    legs: [DVec3; 2],
    angle: f64,
}

fn arc_of(value: &Value) -> Option<Arc> {
    Some(Arc {
        at: vector(value.get("at")?)?,
        legs: [
            vector(value.pointer("/legs/0")?)?,
            vector(value.pointer("/legs/1")?)?,
        ],
        angle: value.get("angle")?.as_f64()?.to_radians(),
    })
}

impl Arc {
    /// How far it stands from its corner in the picture, in points.
    const RADIUS: f64 = 56.0;

    /// Points along the arc at this distance from the corner.
    fn points(&self, radius: f64) -> impl Iterator<Item = DVec3> {
        let [first, second] = self.legs;
        // In the plane of both legs and square to the first. Of a straight angle any will do.
        let across = (second - first * second.dot(first)).try_normalize();
        let across = across.unwrap_or_else(|| first.any_orthonormal_vector());
        let (at, angle) = (self.at, self.angle);
        (0..=32).map(move |step| {
            let (sin, cos) = (angle * f64::from(step) / 32.0).sin_cos();
            at + (first * cos + across * sin) * radius
        })
    }

    /// Returns where the number goes; none if the corner is not in the picture.
    fn draw(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        camera: &Camera,
        nears: &[DVec3],
        theme: &Theme,
    ) -> Option<Pos2> {
        let corner = on_screen(camera, rect, self.at);
        // From the place that was clicked to where both lines meet, which may lie in the open.
        for near in nears {
            let dashes = [*near, self.at].map(|end| on_screen(camera, rect, end));
            if let [Some(from), Some(to)] = dashes
                && from.distance(to) < 20.0 * rect.width()
            {
                let line = Stroke::new(1.5, theme.rule_ink);
                painter.extend(egui::Shape::dashed_line(&[from, to], line, 7.0, 5.0));
            }
        }
        let corner = corner.filter(|corner| rect.contains(*corner))?;
        let beside = on_screen(camera, rect, self.at + camera.right())?;
        let scale = f64::from(beside.distance(corner));
        let radius = Self::RADIUS / scale;
        if !radius.is_finite() {
            return None;
        }
        let legs = self.legs.map(|leg| self.at + leg * radius * 1.4);
        let outside = Stroke::new(4.5, theme.rule_ink);
        let inside = Stroke::new(2.5, theme.rule);
        let arc: Vec<Pos2> = self
            .points(radius)
            .filter_map(|point| on_screen(camera, rect, point))
            .collect();
        for line in [outside, inside] {
            for end in legs.iter().filter_map(|leg| on_screen(camera, rect, *leg)) {
                painter.line_segment([corner, end], line);
            }
            painter.add(egui::Shape::line(arc.clone(), line));
        }
        let middle = arc.get(arc.len() / 2)?;
        Some(pos2(middle.x + 12.0, middle.y))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Arc;

    use frato_session::KernelGeometry;
    use frato_viewport::{PointInput, Projection, Section, StandardView, resolve_point};

    use super::*;
    use crate::measure::{How, Measure, Place};
    use crate::scene;

    const SIZE: DVec2 = DVec2::new(1200.0, 800.0);

    /// Start, end, width and height.
    type Beam = ([f64; 3], [f64; 3], f64, f64);

    /// These beams, seen from the front.
    fn view(beams: &[Beam]) -> (Session, Scene, ViewportState) {
        let mut session = Session::new(Arc::new(KernelGeometry));
        for (start, end, width, height) in beams {
            let beam = json!({"start": start, "end": end, "width": width, "height": height});
            session.execute("beam.create", &beam).unwrap();
        }
        session.wait_idle();
        let mut shown = Scene::new();
        scene::carry(&session.scene(), None, &mut shown);
        let mut viewport = ViewportState::default();
        viewport.camera.projection = Projection::Parallel;
        viewport.camera.set_view(StandardView::Front);
        viewport.camera.fit(&shown.corners(), SIZE);
        (session, shown, viewport)
    }

    #[test]
    fn the_protractor_takes_the_edge_at_the_origin_when_the_origin_is_off() {
        // The entire top edge runs along X through the origin. Neither end is within seven points.
        let beam = ([-1000., 0., -160.], [1000., 0., -160.], 80., 160.);
        let (mut session, scene, mut viewport) = view(&[beam]);
        viewport.camera.set_view(StandardView::Top);
        viewport.camera.fit(&scene.corners(), SIZE);
        let (origin, _) = viewport.camera.project(DVec3::ZERO, SIZE).unwrap();
        let cursor = origin + DVec2::new(3., 0.);
        let mut angles = Angles::default();
        angles.begin();
        for on in [true, false] {
            viewport.input.snap_kinds = if on {
                SnapKinds::ALL
            } else {
                SnapKinds::ALL.without(SnapKind::Origin)
            };
            angles.look(&mut session, (&viewport, &scene), Some((cursor, SIZE)));
            if on {
                assert!(matches!(angles.hovered, Some(Meant::Point(p)) if p == DVec3::ZERO));
            } else {
                assert!(
                    matches!(angles.hovered, Some(Meant::Edge { ends, .. }) if (ends[1] - ends[0]).length() == 2000.)
                );
            }
        }
    }

    /// A rafter that rises 3 on 4 over a tie beam, and before its upper half a board.
    #[test]
    fn two_clicks_on_what_is_seen_give_the_angle_in_the_plane_that_is_chosen() {
        let (mut session, mut scene, mut viewport) = view(&[
            ([0.0; 3], [4000.0, 0.0, 3000.0], 80.0, 160.0),
            ([0.0; 3], [5000.0, 0.0, 0.0], 80.0, 160.0),
            (
                [2600.0, -500.0, 1500.0],
                [3400.0, -500.0, 1500.0],
                80.0,
                1500.0,
            ),
        ]);
        let ids: Vec<u64> = session.scene().items.iter().map(|item| item.id).collect();
        let [rafter, _, board] = <[u64; 3]>::try_from(ids).unwrap();
        let mut angles = Angles::default();
        angles.begin();
        let look = |angles: &mut Angles, session: &mut Session, scene: &Scene, x: f64, z| {
            let place = DVec3::new(x, 0.0, z);
            let (at, _) = viewport.camera.project(place, SIZE).unwrap();
            let at = at + DVec2::new(0.0, 2.0);
            angles.look(session, (&viewport, scene), Some((at, SIZE)));
            angles.hovered.clone()
        };
        // Behind the board its face is meant, and once that is cut away the edge of the rafter.
        let hidden = look(&mut angles, &mut session, &scene, 3000.0, 2250.0);
        assert!(
            matches!(&hidden, Some(Meant::Face { element, .. }) if *element == board),
            "{hidden:?}"
        );
        scene.set_section(Section::new(DVec3::new(0.0, -100.0, 0.0), -DVec3::Y));
        let edge = look(&mut angles, &mut session, &scene, 3000.0, 2250.0).unwrap();
        assert_eq!(edge.element(), Some(rafter));
        // Of a rafter that the section shortens only the rest lights up, and its whole length counts.
        scene.set_section(Section::new(DVec3::new(2500.0, 0.0, 0.0), DVec3::X));
        look(&mut angles, &mut session, &scene, 2000.0, 1500.0);
        let Some(Meant::Edge { ends, .. }) = &angles.hovered else {
            panic!("{:?}", angles.hovered);
        };
        assert!((ends[0].x.max(ends[1].x) - 2500.0).abs() < 1e-6);
        angles.click(&mut session, &Camera::default());
        let steps = |angles: &Angles| {
            let steps = angles.activity(Language::German).unwrap().steps;
            let said = steps.into_iter().filter(|step| !step.value.de.is_empty());
            said.map(|step| (step.value.de, step.copies.unwrap()))
                .collect::<Vec<_>>()
        };
        let said = |all: &[(&str, &str)]| -> Vec<(String, String)> {
            let all = all.iter();
            all.map(|(shown, copied)| ((*shown).to_owned(), (*copied).to_owned()))
                .collect()
        };
        let first = [
            ("36,87°", "36,87"),
            ("5000,0 mm", "5000,0"),
            ("0,00°", "0,00"),
        ];
        assert_eq!(steps(&angles), said(&first));
        // The same edge again is none, and one that was clicked by mistake is taken back.
        angles.click(&mut session, &Camera::default());
        assert!(matches!(&angles.told, Some(Err(why)) if why.de.contains("dieselbe")));
        angles.take_back(&mut session, &Camera::default());
        assert!(steps(&angles).is_empty() && !angles.activity(Language::German).unwrap().goes_back);
        angles.click(&mut session, &Camera::default());
        assert_eq!(steps(&angles), said(&first));
        // At the end that the section leaves of the tie beam: after an edge no corner is meant, and until the pointer moves it is called what it was
        // taken for.
        for _ in 0..2 {
            let end = look(&mut angles, &mut session, &scene, 2495.0, 0.0);
            assert!(matches!(&end, Some(Meant::Edge { .. })), "{end:?}");
            let name = angles.hovered.as_ref().unwrap().name(angles.is_start());
            assert_eq!(name.de, "Kante");
            if !angles.is_complete() {
                angles.click(&mut session, &Camera::default());
            }
        }
        // atan(3 / 4) is 36.87.
        let both = [
            ("36,87°", "36,87"),
            ("143,13°", "143,13"),
            ("36,87°", "36,87"),
            ("0,00°", "0,00"),
        ];
        assert_eq!(steps(&angles), said(&both));
        // Square to X the tie beam is a point. Then the picture says how to look, and the number goes with it.
        let camera = &mut viewport.camera;
        angles.choose_plane(3, &mut session, camera);
        assert!(matches!(&angles.told, Some(Err(why)) if why.de.contains("nur ein Punkt")));
        angles.choose_plane(1, &mut session, camera);
        assert_eq!(steps(&angles), said(&both));
        camera.set_view(StandardView::Top);
        angles.follow(&mut session, camera);
        assert_eq!(steps(&angles)[0].0, "0,00°");
        // The next click begins the next angle.
        angles.type_point(DVec3::ZERO, &mut session, camera);
        assert!(steps(&angles).is_empty());
        for point in [DVec3::X, DVec3::Y] {
            angles.type_point(point, &mut session, camera);
        }
        assert_eq!(steps(&angles)[0].0, "90,00°");
    }

    /// Joists 80 wide with 625 from one to the next leave 545 between them, wherever they are clicked. The third begins at
    /// y 1250 and is off by 0.1 over its 4000.
    #[test]
    fn a_distance_is_square_between_parallel_sides_and_from_a_corner_to_a_side() {
        let joist = |from: f64, to: f64| ([0.0, from, 0.0], [4000.0, to, 0.0], 80.0, 200.0);
        let (mut session, ..) =
            view(&[joist(0.0, 0.0), joist(625.0, 625.0), joist(1250.0, 1250.1)]);
        let ids: Vec<u64> = session.scene().items.iter().map(|item| item.id).collect();
        let side =
            |x: f64, y: f64, z: f64, index: usize| Place::Side(DVec3::new(x, y, z), ids[index]);
        let mark = |x: f64, y: f64, z: f64| Place::Mark(DVec3::new(x, y, z));
        // Up from the inner side of the first joist.
        let typed = Place::Open(DVec3::new(500.0, 80.0, 600.0));
        for (name, first, second, how, wanted) in [
            (
                "faces",
                side(500.0, 80.0, 100.0, 0),
                side(3000.0, 625.0, 50.0, 1),
                How::Square,
                545.0,
            ),
            (
                "upper edges",
                side(500.0, 80.0, 200.0, 0),
                side(3000.0, 625.0, 200.0, 1),
                How::Square,
                545.0,
            ),
            // At x = 500 it has come from 1250 to 1250.0125.
            (
                "a joist that is off by a hair",
                side(500.0, 80.0, 100.0, 0),
                side(3000.0, 1250.075, 50.0, 2),
                How::Square,
                1170.0125,
            ),
            (
                "a corner and a face",
                mark(0.0, 80.0, 0.0),
                side(3000.0, 625.0, 50.0, 1),
                How::Square,
                545.0,
            ),
            // 625 across and 200 down.
            (
                "an edge and a corner",
                side(3000.0, 625.0, 0.0, 1),
                mark(0.0, 0.0, 200.0),
                How::Square,
                625f64.hypot(200.0),
            ),
            // 3000 along, 625 across and 200 down.
            (
                "a corner and the middle of an edge",
                mark(0.0, 0.0, 200.0),
                mark(3000.0, 625.0, 0.0),
                How::Points,
                (3000f64.powi(2) + 625f64.powi(2) + 200f64.powi(2)).sqrt(),
            ),
            (
                "typed as @0;0;500",
                side(500.0, 80.0, 100.0, 0),
                typed,
                How::Points,
                500.0,
            ),
            (
                "one face twice",
                side(500.0, 80.0, 100.0, 0),
                side(530.0, 80.0, 60.0, 0),
                How::Points,
                50.0,
            ),
            // 3500 along and 40 across.
            (
                "a side and an end",
                side(500.0, 80.0, 100.0, 0),
                side(4000.0, 40.0, 100.0, 0),
                How::Askew,
                3500f64.hypot(40.0),
            ),
        ] {
            let mut measure = Measure::default();
            measure.begin();
            measure.take(first, &mut session);
            // The pointer says what the click will give.
            measure.look(Some(second), &mut session);
            let ahead = measure.shown();
            measure.take(second, &mut session);
            assert_eq!(measure.shown(), ahead, "{name}");
            let found = ahead.unwrap();
            assert_eq!(found.how, how, "{name}");
            let length = found.ends.0.distance(found.ends.1);
            assert!((length - wanted).abs() < 1e-4, "{name}: {length}");
        }
    }

    /// Two joists 700 apart from above: a click there means their upper edges, though the lower ones lie at the same
    /// places of the picture. And a post means itself, though the X axis runs through the picture behind it.
    #[test]
    fn a_click_for_a_distance_means_what_is_seen_there() {
        let joist = |y: f64| ([0.0, y, 0.0], [5000.0, y, 0.0], 100.0, 200.0);
        let (mut session, scene, mut viewport) = view(&[joist(0.0), joist(700.0)]);
        let clicked = |viewport: &ViewportState, scene: &Scene, at: DVec3| {
            let (at, _) = viewport.camera.project(at, SIZE).unwrap();
            let input = PointInput {
                aids_behind: false,
                ..PointInput::default()
            };
            let found = resolve_point(scene, &viewport.camera, SIZE, at, &input);
            Place::clicked(&found, (viewport, scene), (at, SIZE))
        };
        viewport.camera.set_view(StandardView::Top);
        let mut measure = Measure::default();
        measure.begin();
        for (x, y) in [(900.0, 100.0), (3700.0, 700.0)] {
            let place = clicked(&viewport, &scene, DVec3::new(x, y, 0.0));
            assert!(
                matches!(place, Place::Side(at, _) if at.z == 200.0),
                "{place:?}"
            );
            measure.take(place, &mut session);
        }
        let (from, to) = measure.shown().unwrap().ends;
        assert!(
            (to - from).abs_diff_eq(DVec3::Y * 600.0, 1e-6),
            "{from} {to}"
        );

        let post = (
            [1000.0, -2000.0, -500.0],
            [1000.0, -2000.0, 2500.0],
            400.0,
            400.0,
        );
        let (_, scene, viewport) = view(&[post]);
        let bounds = *scene.entries()[0].world_bounds().unwrap();
        let place = clicked(&viewport, &scene, bounds.centre().with_z(0.0));
        assert!(
            matches!(place, Place::Side(at, _) if (at.y - bounds.min.y).abs() < 1e-6),
            "{place:?}"
        );
    }
}
