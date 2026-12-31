//! What the plans of a permit are asked for, and which plans that comes to for the house as it is now.

use std::collections::BTreeMap;

use frato_command::{Choice, CommandError, Message, number};
use frato_drawing::{Figures, Language};
use frato_geom::{DVec3, Plane};
use frato_wall::Wall;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::house::{House, ONE_GROUND, Storey, ground_storey, only_called_ground};
use super::{CUT, PermitAsk, SAME, SHOWN, Show, Side, by_compass, height_text, same};
use crate::commands::refused;
use crate::doc::Doc;
use crate::ground_plan::{GroundAsk, Lie, figures, no_walls};
use crate::one_level::storey_height;
use crate::params::{Args, bad};
use crate::plan_sheets::{Request, Scope};
use crate::room_names::{say_astray, square_metres};
use crate::rooms::storeys_of;
use crate::session::Session;

/// The page of a plan that is kept. Its place in the set says which one it is.
pub(crate) const NO_PAGE: [usize; 2] = [0, 0];

/// What a kept permit view contributes to its set, without projecting the parts.
pub(crate) struct PermitState {
    pub shown: bool,
    pub trace: Option<(&'static str, Plane)>,
}

/// The ground lies no farther than this from the floor, in mm.
const FARTHEST: f64 = 20_000.0;

/// What all plans of a permit are asked for together. A set of them in the drawing keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Asked {
    #[serde(default, skip_serializing_if = "crate::building::Stage::is_change")]
    pub stage: crate::building::Stage,
    /// Which kinds of plans, as the parameter `views` calls them. Empty for all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<String>,
    pub scale: f64,
    pub text: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub metres: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub german: bool,
    /// Each on a sheet of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub single: bool,
    /// As the parameters call them, if somebody chose them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<String>,
    #[serde(flatten)]
    pub rest: BTreeMap<String, Value>,
}

/// What an elevation, a section or a ground plan is, whatever it is drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Kind(Show);

/// One of the plans that are asked for.
pub(crate) struct Wanted {
    /// The key under which its print is kept.
    pub key: String,
    /// What it is called now.
    pub name: String,
    /// The same in both languages.
    pub called: Message,
    /// The storey of a ground plan.
    pub storey: Option<Message>,
    pub scope: Scope,
    show: Show,
}

/// The plans that a permit asks for now, in their order, and what there is to say about them.
pub(crate) struct Plans {
    pub wanted: Vec<Wanted>,
    pub notes: Vec<Message>,
}

impl Kind {
    /// The kind of plans that it is one of, as the parameter `views` calls it.
    pub fn view(self) -> &'static str {
        match self.0 {
            Show::Elevation(_) => "elevations",
            Show::Section { .. } => "sections",
            Show::Ground { .. } => "ground_plans",
        }
    }

    pub fn is_ground(self) -> bool {
        matches!(self.0, Show::Ground { .. })
    }

    pub fn wants_marks(self) -> bool {
        matches!(self.0, Show::Ground { sections: true })
    }

    pub fn is_same(self, other: Self) -> bool {
        self.is_ground() && other.is_ground() || self == other
    }
}

impl Wanted {
    pub fn kind(&self) -> Kind {
        Kind(self.show)
    }
}

/// Whether letters of a permit can have this height. Answers with what is wrong with it.
fn check_text(text: f64) -> Result<f64, CommandError> {
    if frato_drawing::TEXT_HEIGHTS.contains(&text) {
        return Ok(text);
    }
    Err(bad(
        "text",
        "lies between 1.8 and 5 mm",
        "Die Schrifthöhe liegt zwischen 1,8 und 5 mm",
    ))
}

fn check_ground(ground: f64) -> Result<f64, CommandError> {
    if (-FARTHEST..=FARTHEST).contains(&ground) {
        return Ok(ground);
    }
    Err(bad(
        "ground",
        "lies between -20000 and 20000",
        "Das Gelände liegt zwischen -20000 und 20000",
    ))
}

impl Asked {
    pub fn of(args: &Args, german: bool) -> Result<Self, CommandError> {
        let scale = args.choice("scale").and_then(|own| own.parse().ok());
        let given = |name: &str| {
            let own = args.choice(name).filter(|_| args.given(name));
            own.map(str::to_owned)
        };
        Ok(Self {
            stage: crate::building::Stage::of(args),
            views: kinds_in(args).unwrap_or_default(),
            scale: scale.unwrap_or(100.0),
            text: check_text(args.number("text").unwrap_or(2.0))?,
            ground: args.number("ground").map(check_ground).transpose()?,
            closed: args.choice("walls") != Some("built"),
            metres: args.choice("units") == Some("m"),
            german,
            single: args.choice("sheets") == Some("single"),
            paper: given("paper"),
            orientation: given("orientation"),
            rest: BTreeMap::new(),
        })
    }

    /// Takes over what somebody changes at plans that are there: only what they gave. False if that is nothing.
    pub fn change(&mut self, args: &Args, german: Option<bool>) -> Result<bool, CommandError> {
        let before = self.clone();
        if let Some(text) = args.given_number("text") {
            self.text = check_text(text)?;
        }
        if let Some(ground) = args.given_number("ground") {
            self.ground = Some(check_ground(ground)?);
        }
        if args.given("walls") {
            self.closed = args.choice("walls") != Some("built");
        }
        if args.given("units") {
            self.metres = args.choice("units") == Some("m");
        }
        if args.given("stage") {
            self.stage = crate::building::Stage::of(args);
        }
        self.german = german.unwrap_or(self.german);
        Ok(*self != before)
    }

    /// Takes over the paper and how it lies, if somebody says so.
    pub fn on_paper(&mut self, args: &Args) {
        for (name, own) in [
            ("paper", &mut self.paper),
            ("orientation", &mut self.orientation),
        ] {
            if let Some(given) = args.choice(name).filter(|_| args.given(name)) {
                *own = Some(given.to_owned());
            }
        }
    }

    /// Takes in further kinds of plans. Those that somebody names are wanted.
    pub fn add_views(&mut self, args: &Args) -> Vec<String> {
        let more = kinds_in(args).unwrap_or_default();
        if !self.views.is_empty() {
            for own in &more {
                if !self.views.contains(own) {
                    self.views.push(own.clone());
                }
            }
        }
        more
    }

    pub fn language(&self) -> Language {
        if self.german {
            Language::German
        } else {
            Language::English
        }
    }

    pub fn shows(&self, what: &str) -> bool {
        self.views.is_empty() || self.views.iter().any(|own| own == what)
    }

    /// Whether plans can be asked for this. A file can say anything.
    pub fn is_sound(&self) -> bool {
        let is_kind = |own: &String| SHOWN.iter().any(|known: &Choice| known.key == own.as_str());
        self.views.iter().all(is_kind)
            && (1.0..=1000.0).contains(&self.scale)
            && check_text(self.text).is_ok()
            && self.ground.is_none_or(|own| check_ground(own).is_ok())
    }

    /// What one of the plans is asked for. It stands on this page of how many.
    pub fn request(&self, wanted: &Wanted, page: [usize; 2]) -> Request {
        let show = match wanted.show {
            Show::Ground { .. } => Show::Ground {
                sections: self.shows("sections"),
            },
            other => other,
        };
        let ask = PermitAsk {
            stage: self.stage,
            show,
            scale: self.scale,
            text: self.text,
            ground: self.ground,
            closed: self.closed,
            metres: self.metres,
            page,
        };
        let cut = matches!(show, Show::Ground { .. }).then_some(GroundAsk {
            stage: self.stage,
            cut: CUT,
            beams: false,
            closed: self.closed,
            metres: self.metres,
        });
        // A sheet that is kept has its number from its place in the set.
        let number = Some(page).filter(|page| *page != NO_PAGE);
        let number = number.map(super::number_of).unwrap_or_default();
        let (name, scope) = (wanted.name.clone(), wanted.scope.clone());
        Request::permit(name, number, scope, self.german, ask, cut)
    }

    /// The same for plans that were printed: what the first one was asked for, and the kinds that all are of.
    pub fn of_prints(requests: &[&Request]) -> Option<Self> {
        let first = requests.first()?;
        let ask = first.permit?;
        let kinds: Vec<&str> = (requests.iter())
            .filter_map(|own| Some(Kind(own.permit?.show).view()))
            .collect();
        let views = SHOWN.iter().map(|own| own.key);
        let views: Vec<String> = views
            .filter(|own| kinds.contains(own))
            .map(str::to_owned)
            .collect();
        Some(Self {
            stage: ask.stage,
            views: if views.len() == SHOWN.len() {
                Vec::new()
            } else {
                views
            },
            scale: ask.scale,
            text: ask.text,
            ground: ask.ground,
            closed: ask.closed,
            metres: ask.metres,
            german: first.german,
            single: false,
            paper: None,
            orientation: None,
            rest: BTreeMap::new(),
        })
    }
}

fn kinds_in(args: &Args) -> Option<Vec<String>> {
    let own = args.choices("views").filter(|own| !own.is_empty())?;
    Some(own.iter().map(|own| (*own).to_owned()).collect())
}

impl PermitAsk {
    pub(crate) fn kind(&self) -> Kind {
        Kind(self.show)
    }

    /// Whether the plan is one that is kept: that gets its page when it is drawn.
    pub(crate) fn is_kept(&self) -> bool {
        self.page == NO_PAGE
    }

    /// On which sheet of how many it was printed.
    pub(crate) fn page(&self) -> [usize; 2] {
        self.page
    }

    /// What a kept plan of this kind is called. The side of an elevation is called after the point of the compass
    /// where that is known, see [`Session::side_now`].
    pub(crate) fn name(&self, storey: Option<&str>, german: bool) -> String {
        match (self.show, storey) {
            (Show::Elevation(side), _) => side.name(german).to_owned(),
            (Show::Section { across }, _) => section_name(across, german).to_owned(),
            (Show::Ground { .. }, storey) => ground_name(storey, german),
        }
    }
}

/// Says which storey ±0.00 is the floor of, unless that is plain: if its floor is not at the height 0 of the drawing, if
/// another storey lies a little higher or lower, if walls without a storey stand `nearer` to the height 0, or if it
/// encloses no room although another one does.
fn say_zero(storeys: &[Storey], is_nearer: bool, figures: Figures) -> Option<Message> {
    use frato_command::Language;
    let own = ground_storey(storeys)?;
    let least = same(figures);
    let others = storeys.iter().filter(|other| {
        let away = (other.floor - own.floor).abs();
        (least..=ONE_GROUND).contains(&away)
    });
    let others: Vec<&Storey> = others.collect();
    let is_off = own.floor.abs() >= 1.0;
    let is_called = only_called_ground(storeys).is_some();
    let is_open = !is_called && !own.has_rooms && storeys.iter().any(|own| own.has_rooms);
    if !is_off && others.is_empty() && !is_nearer && !is_open {
        return None;
    }
    let mut said = Message::new(
        format!("±0.00 is the floor of the storey {}", own.name.en),
        format!("±0,00 ist der Fußboden im Geschoss {}", own.name.de),
    );
    if is_off {
        let (en, de) = if own.floor > 0.0 {
            ("above", "über")
        } else {
            ("below", "unter")
        };
        let away = own.floor.abs();
        said.en += &format!(", {away:.0} mm {en} the height 0 of the drawing");
        said.de += &format!(", {away:.0} mm {de} der Höhe 0 der Zeichnung");
    }
    if is_nearer {
        said.en += ", because the walls without a storey do not count for it";
        said.de += ", weil die Wände ohne Geschoss dafür nicht zählen";
    }
    said.en += ".";
    said.de += ".";
    if is_open {
        said.en += " Its walls enclose no room.";
        said.de += " Seine Wände schließen keinen Raum ein.";
    }
    let list = |language: Language| {
        let marks = others.iter().map(|other| {
            let height = height_text(other.floor - own.floor, figures, language);
            format!("{} {height}", other.name.get(language))
        });
        marks.collect::<Vec<_>>().join(", ")
    };
    if !others.is_empty() {
        said.en += &format!(
            " With a height mark of their own: {}.",
            list(Language::English)
        );
        said.de += &format!(" Mit eigener Höhenmarke: {}.", list(Language::German));
    }
    if !is_called && (is_open || !others.is_empty()) {
        said.en += " A storey called EG goes first, if only one is called so.";
        said.de += " Ein Geschoss mit dem Namen EG geht vor, wenn nur eines so heißt.";
    }
    Some(said)
}

/// Says where the floor of a storey lies higher or lower than its finished floor.
fn say_steps(storey: &Storey) -> impl Iterator<Item = Message> {
    use frato_command::Language;
    storey.floors.beside(storey).map(|(top, area)| {
        let away = (top - storey.floor).abs();
        let (en, de) = if top > storey.floor {
            ("higher", "höher")
        } else {
            ("lower", "tiefer")
        };
        let area = |language| number(square_metres(area), 1, language);
        Message::new(
            format!(
                "{}: the floor lies {away:.0} mm {en} in a part of {} m².",
                storey.name.en,
                area(Language::English)
            ),
            format!(
                "{}: Der Fußboden liegt in einem Teil von {} m² um {away:.0} mm {de}.",
                storey.name.de,
                area(Language::German)
            ),
        )
    })
}

/// The same in both languages.
fn both(name: impl Fn(bool) -> String) -> Message {
    Message::new(name(false), name(true))
}

fn section_name(across: bool, german: bool) -> &'static str {
    match (across, german) {
        (false, true) => "Längsschnitt",
        (true, true) => "Querschnitt",
        (false, false) => "Longitudinal section",
        (true, false) => "Cross section",
    }
}

fn ground_name(storey: Option<&str>, german: bool) -> String {
    let word = if german { "Grundriss" } else { "Ground plan" };
    match storey {
        Some(storey) => format!("{word} {storey}"),
        None => word.to_owned(),
    }
}

/// How the points of the compass lie to a house.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Compass {
    lie: Lie,
    north: f64,
}

impl Compass {
    /// None if the project does not say where north is, or if nothing is built that lies in a way.
    pub fn of(doc: &Doc) -> Option<Self> {
        let north = doc.project.north?;
        let lie = super::lie_of(doc)?;
        Some(Self { lie, north })
    }

    /// What the elevation of a side is called by it.
    pub fn name(&self, ask: &PermitAsk, german: bool) -> Option<String> {
        let Show::Elevation(side) = ask.show else {
            return None;
        };
        Some(by_compass(side.toward(self.lie), self.north, german))
    }
}

impl Session {
    /// Older sections of single timbers used the longer side. The file keeps
    /// only "across", not the direction when a dimension was put there.
    pub(crate) fn former_section_right(&self, ask: PermitAsk) -> Option<DVec3> {
        let Show::Section { across } = ask.show else {
            return None;
        };
        let doc = self.history.state().at_stage(ask.stage);
        let house = self.house_of(&doc)?;
        house.loose.as_ref()?;
        let toward = house.section_toward(house.longer_side(), across);
        Some(toward.perp().extend(0.0))
    }

    /// The plans that these come to now.
    pub(crate) fn permit_plans(&self, asked: &Asked) -> Result<Plans, CommandError> {
        let german = asked.german;
        let [elevations, sections, grounds] =
            ["elevations", "sections", "ground_plans"].map(|what| asked.shows(what));
        let original = self.history.state();
        let doc = original.at_stage(asked.stage);
        let change = asked.stage == crate::building::Stage::Change;
        let visible: &Doc = if change { original } else { &doc };
        let house = self
            .house_of(&doc)
            .or_else(|| self.house_of(original).filter(|_| change))
            .ok_or_else(|| {
                refused(
                    "Nothing is built here that the plans for a permit could show.",
                    "Hier ist nichts gebaut, was die Pläne für den Bauantrag zeigen könnten.",
                )
            })?;
        let mut wanted: Vec<Wanted> = Vec::new();
        let sides = if asked.single {
            Side::ALL
        } else {
            Side::AROUND
        };
        for side in sides.into_iter().filter(|_| elevations) {
            wanted.push(Wanted {
                key: format!("permit {}", side.name(false).to_lowercase()),
                name: side.title(house.lie, self.north(), german),
                called: both(|german| side.title(house.lie, self.north(), german)),
                storey: None,
                scope: Scope::All,
                show: Show::Elevation(side),
            });
        }
        let mut without: Option<Message> = None;
        for across in [false, true].into_iter().filter(|_| sections) {
            let name = section_name(across, german);
            let (at, toward) = house.section(across);
            if !Self::is_met(&doc, at, toward) {
                without = Some(Message::new(
                    format!("{name}: not drawn, because it would run through no part."),
                    format!("{name}: nicht gezeichnet, weil er durch kein Teil gehen würde."),
                ));
                continue;
            }
            wanted.push(Wanted {
                key: format!("permit section {}", usize::from(across) + 1),
                name: name.to_owned(),
                called: both(|german| section_name(across, german).to_owned()),
                storey: None,
                scope: Scope::All,
                show: Show::Section { across },
            });
        }
        let show = Show::Ground { sections };
        let mut storeys = storeys_of(visible);
        storeys.retain(|(_, scope)| grounds && self.has_plan_walls(visible, scope));
        for (storey, scope) in storeys {
            let name = if german { &storey.de } else { &storey.en };
            let (en, de) = (&storey.en, &storey.de);
            wanted.push(Wanted {
                key: format!("permit ground {name}"),
                name: ground_name(Some(name), german),
                called: both(|german| ground_name(Some(if german { de } else { en }), german)),
                storey: Some(storey),
                scope,
                show,
            });
        }
        let mut no_ground = None;
        if house.loose.is_some() && grounds {
            if self.has_posts(visible, &house) {
                wanted.push(Wanted {
                    key: "permit ground".into(),
                    name: ground_name(None, german),
                    called: both(|german| ground_name(None, german)),
                    storey: None,
                    scope: Scope::All,
                    show,
                });
            } else {
                no_ground = Some(Message::new(
                    "Ground plan: not drawn, because no post is cut 1000 above the lowest point. `overview views=top` draws the building from above.",
                    "Grundriss: nicht gezeichnet, weil 1000 über dem tiefsten Punkt kein Pfosten geschnitten wird. „übersicht ansichten=oben“ zeichnet den Bau von oben.",
                ));
            }
        }
        if wanted.is_empty() {
            let why = without.or(no_ground);
            return Err(why.map_or_else(no_walls, CommandError::Refused));
        }
        let mut notes: Vec<Message> = without.into_iter().chain(no_ground).collect();
        notes.extend(self.said_of_house(asked, &house));
        Ok(Plans { wanted, notes })
    }

    /// Whether a ground plan of a building of single timbers shows something.
    fn has_posts(&self, doc: &Doc, house: &House<'_>) -> bool {
        let standing = self.standing_in(doc, house.cut(), &house.lie);
        !(standing.posts.is_empty() && standing.leaning == 0)
    }

    /// Whether a wall without a storey stands nearer to the height 0 than the ground storey.
    fn is_nearer(&self, house: &House<'_>) -> bool {
        let foot = ground_storey(&house.storeys).map_or(0.0, |own| own.foot.abs());
        let is_near =
            |wall: &&Wall| wall.storey.is_empty() && storey_height(wall).abs() < foot - SAME;
        self.walls_without_storey(false) > 0 && house.walls.iter().any(is_near)
    }

    /// What a set that is kept says of its heights whenever it is drawn anew: the drawing does not know how they were when
    /// it was made, so it says it if ±0.00 is not the height 0 of the drawing or a floor has a step.
    pub(crate) fn heights_of_permit(&self, asked: &Asked) -> Vec<Message> {
        let doc = self.history.state().at_stage(asked.stage);
        let Some(house) = self.house_of(&doc) else {
            return Vec::new();
        };
        let steps: Vec<Message> = house.storeys.iter().flat_map(say_steps).collect();
        if house.zero.abs() < 1.0 && steps.is_empty() {
            return steps;
        }
        let is_nearer = self.is_nearer(&house);
        let zero = say_zero(&house.storeys, is_nearer, figures(asked.metres));
        zero.into_iter().chain(steps).collect()
    }

    /// What whoever asked for these plans has to know of the house.
    fn said_of_house(&self, asked: &Asked, house: &House<'_>) -> Vec<Message> {
        let mut notes = Vec::new();
        let zero = house.zero;
        let grounds = asked.shows("ground_plans");
        let heights = asked.shows("elevations") || asked.shows("sections");
        // A roof is in no storey either, and nobody looks for that on a ground plan.
        let has_storeys = !crate::storey_names::storeys(self.history.state()).is_empty();
        if has_storeys && self.walls_without_storey(false) > 0 {
            notes.extend(self.said_without_storey(false).filter(|_| grounds));
        }
        let is_nearer = has_storeys && self.is_nearer(house);
        if heights || is_nearer {
            notes.extend(say_zero(&house.storeys, is_nearer, figures(asked.metres)));
        }
        if heights {
            notes.extend(house.storeys.iter().flat_map(say_steps));
        }
        if asked.ground.is_none() && heights {
            let from = if house.loose.is_some() {
                "der Höhe 0 der Zeichnung"
            } else {
                "dem Fußboden im Erdgeschoss"
            };
            let mut said = Message::new(
                "Nobody said how high the ground is; it is drawn at ±0.00. The field “Height of the ground” or `ground=` gives it.",
                format!(
                    "Die Höhe des Geländes ist nicht angegeben; es liegt bei ±0,00. Das Feld „Höhe des Geländes“ oder „gelände=“ legt sie fest, gemessen ab {from}."
                ),
            );
            if let Some(lowest) = self.reach_below(house.doc, zero) {
                use frato_command::Language::{English, German};
                let at = |language| height_text(lowest - zero, figures(asked.metres), language);
                said.en += &format!(" The building reaches down to {}.", at(English));
                said.de += &format!(" Das Gebäude reicht bis {} hinunter.", at(German));
            }
            notes.push(said);
        }
        if grounds {
            notes.extend(say_astray(&crate::rooms::rooms_of(house.doc, true)));
        }
        notes
    }

    /// Which of these plans of a permit show something now. It is worked out without drawing them.
    pub(crate) fn permits_that_show<'a>(
        &self,
        requests: impl Iterator<Item = &'a Request>,
    ) -> Vec<PermitState> {
        let requests: Vec<_> = requests.collect();
        let stage = |r: &Request| r.permit.map(|a| a.stage).unwrap_or_default();
        let batches = requests.chunk_by(|a, b| stage(a) == stage(b));
        let mut states = Vec::with_capacity(requests.len());
        for batch in batches {
            if let Some(first) = batch.first() {
                states.extend(self.shown_in(batch.iter().copied(), stage(first)));
            }
        }
        states
    }

    fn shown_in<'a>(
        &self,
        requests: impl Iterator<Item = &'a Request>,
        stage: crate::building::Stage,
    ) -> Vec<PermitState> {
        let original = self.history.state();
        let doc = original.at_stage(stage);
        let visible: &Doc = if stage.is_change() { original } else { &doc };
        let house = self
            .house_of(&doc)
            .or_else(|| self.house_of(original).filter(|_| stage.is_change()));
        let cuts = [false, true].map(|across| {
            let house = house.as_ref()?;
            let (at, toward) = house.section(across);
            if !Self::is_met(&doc, at, toward) {
                return None;
            }
            let plane = Plane::new(at.extend(house.zero), toward.extend(0.0)).ok()?;
            Some((*super::views::LETTERS.get(usize::from(across))?, plane))
        });
        let shows = |request: &Request| {
            let other = |shown| PermitState { shown, trace: None };
            let (Some(house), Some(ask)) = (&house, request.permit) else {
                return other(false);
            };
            match ask.show {
                Show::Elevation(_) => other(true),
                Show::Section { across } => {
                    let [along, over] = cuts;
                    let trace = if across { over } else { along };
                    PermitState {
                        shown: trace.is_some(),
                        trace,
                    }
                }
                // The one of a building without walls is no storey of a house.
                Show::Ground { .. } if request.scope == Scope::All => {
                    other(house.loose.is_some() && self.has_posts(visible, house))
                }
                Show::Ground { .. } => other(self.has_plan_walls(visible, &request.scope)),
            }
        };
        requests.map(shows).collect()
    }
}
