//! The plans of a building permit: `sheet.permit` draws the four elevations, two sections and a ground plan of each
//! storey, all on sheets of one size in one file. What they show is in `docs/specs/permit-plans.md`. The ground
//! plans come from `ground_plan.rs`; here are the elevations, the sections and what all of them have in common.

mod asked;
mod house;
mod timbers;
mod views;

use std::cell::OnceCell;
use std::collections::HashSet;
use std::ops::Range;
use std::path::PathBuf;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec, number,
};
use frato_drawing::{Figures, PlanInput, PlanPart, metres};
use frato_geom::{Areas, DVec2};
use frato_roof::LineKind;
use frato_timber::ElementId;
use frato_wall::{Layer, LayerRole, Wall};
use serde::{Deserialize, Serialize};

use crate::checks::guarded;
use crate::doc::Doc;
use crate::element_list::Cargo;
use crate::floor_plan::FloorPlan;
use crate::ground_plan::{Level, Lie, UNITS, language_of, length};
use crate::modules::Module;
use crate::params::{Args, need};
use crate::plan_sheets::{Request, Scope};
use crate::recipe::Recipe;
use crate::rooms::{WallKey, boundary_key, rooms_of, storeys_of};
use crate::session::Session;
use crate::sheets::kept::Groups;
use crate::sheets::{Format, LANGUAGES, ORIENTATION, PAPERS, Print};
use crate::specs::{choice, p, spec, t};
use crate::wall_lines::hull;
use crate::wall_plan::inward;
use house::{Covered, House, OwnFloors, Slope, Storey, finished, ground_storey};
use timbers::box_along;
pub(crate) use timbers::section_at;

pub(crate) use asked::{Asked, Compass, Kind, NO_PAGE, Wanted};

/// The parts that closed surfaces take the place of, those that make them up, and what they do not show.
type Surfaces = (HashSet<ElementId>, Vec<PlanPart>, Vec<Message>);

/// What several plans of one state of the drawing have in common and is worked out once for all of them.
pub(crate) struct Shared {
    /// Without their shape the parts are enough to compare two states of the drawing.
    pub(crate) with_mesh: bool,
    surfaces: OnceCell<Surfaces>,
    before: OnceCell<Surfaces>,
    /// The elements of a load plan and the marked parts left behind.
    pub(crate) cargo: OnceCell<(Vec<Cargo>, Option<Message>)>,
    /// The parts that have one sheet together.
    pub(crate) groups: OnceCell<Groups>,
}

impl Shared {
    pub(crate) fn new(with_mesh: bool) -> Self {
        let surfaces = OnceCell::new();
        Self {
            with_mesh,
            surfaces,
            before: OnceCell::new(),
            cargo: OnceCell::new(),
            groups: OnceCell::new(),
        }
    }
}

/// The ground plans of a permit are cut so high over the finished floor, in mm.
const CUT: f64 = 1000.0;
/// So thick is the covering of a roof without layers drawn, in mm.
const COVERING: f64 = 1.0;
/// So far a section stays away from the face of a wall that runs along it, and from the ridge, in mm.
const BESIDE: f64 = 100.0;

/// A level part thinner than this both ways is a beam that lowers the room under it, in mm.
const BEAM: f64 = 400.0;

/// Heights nearer to each other than this are one, in mm.
const SAME: f64 = 5.0;
/// A roof surface up to this pitch is flat and gets none, in radians.
const FLAT: f64 = 0.02;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "sheet.permit" => session.sheet_permit(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

static SHOWN: [Choice; 3] = [
    choice("elevations", "Four elevations", "Vier Ansichten"),
    choice("sections", "Two sections", "Zwei Schnitte"),
    choice(
        "ground_plans",
        "A ground plan of each storey",
        "Grundriss je Geschoss",
    ),
];

static WALLS: [Choice; 2] = [
    choice("closed", "As closed surfaces", "Als geschlossene Flächen"),
    choice(
        "built",
        "As built, with timbers and layers",
        "Wie gebaut, mit Hölzern und Schichten",
    ),
];

static SCALES: [Choice; 5] = [
    choice("20", "1:20", "1:20"),
    choice("25", "1:25", "1:25"),
    choice("50", "1:50", "1:50"),
    choice("100", "1:100", "1:100"),
    choice("200", "1:200", "1:200"),
];

static SHEETS: [Choice; 2] = [
    Choice {
        also: &["zusammen"],
        ..choice("together", "As many as fit", "So viele wie passen")
    },
    Choice {
        also: &["einzeln", "1"],
        ..choice("single", "One", "Eine")
    },
];

pub(crate) const VIEWS: ParamSpec = p(
    "views",
    "Which plans; all if left out",
    "Welche Pläne; ohne Angabe alle",
    ParamKind::Choices(&SHOWN),
    Fallback::Optional,
);

pub(crate) const SCALE: ParamSpec = p(
    "scale",
    "Scale",
    "Maßstab",
    ParamKind::Choice(&SCALES),
    Fallback::Text("100"),
);

pub(crate) const PERMIT_PAPER: ParamSpec = p(
    "paper",
    "Paper; the smallest that holds every plan if left out",
    "Papier; ohne Angabe das kleinste, auf das jeder Plan passt",
    ParamKind::Choice(&PAPERS),
    Fallback::Optional,
);

pub(crate) const TOGETHER: ParamSpec = p(
    "sheets",
    "Views on each sheet",
    "Ansichten je Blatt",
    ParamKind::Choice(&SHEETS),
    Fallback::Text("together"),
);

pub(crate) const TEXT: ParamSpec = p(
    "text",
    "Height of the letters on the paper in mm",
    "Schrifthöhe auf dem Papier in mm",
    ParamKind::Number,
    Fallback::Number(2.0),
);

pub(crate) const CLOSED: ParamSpec = p(
    "walls",
    "Walls, floors and roofs where they are cut",
    "Wände, Decken und Dächer im Schnitt",
    ParamKind::Choice(&WALLS),
    Fallback::Text("closed"),
);

pub(crate) const GROUND: ParamSpec = p(
    "ground",
    "Height of the ground, measured from the finished floor of the ground storey; below it is negative",
    "Höhe des Geländes, gemessen ab dem fertigen Fußboden im Erdgeschoss; darunter ist sie negativ",
    ParamKind::Length,
    Fallback::Optional,
);

static SPECS: &[CommandSpec] = &[spec(
    "sheet.permit",
    t("permit", "bauantrag"),
    t("Plans for a permit", "Pläne für den Bauantrag"),
    t(
        "Draws all plans of the house for a building permit to scale in one file: four elevations, one section along the ridge and one across it, and a ground plan of each storey, with heights, pitches, rooms and dimensions. As PDF, or as SVG or DXF with one file for each plan.",
        "Zeichnet alle Pläne des Hauses für den Bauantrag im Maßstab in eine Datei: vier Ansichten, einen Längsschnitt, einen Querschnitt und einen Grundriss je Geschoss, mit Höhen, Dachneigungen, Räumen und Maßen. Als PDF, oder als SVG oder DXF mit einer Datei je Plan.",
    ),
    CommandGroup::List,
    None,
    &[
        p(
            "path",
            "File (.pdf, .svg or .dxf)",
            "Datei (.pdf, .svg oder .dxf)",
            ParamKind::Path,
            Fallback::Required,
        ),
        VIEWS,
        SCALE,
        PERMIT_PAPER,
        ORIENTATION,
        TOGETHER,
        TEXT,
        CLOSED,
        GROUND,
        UNITS,
        p(
            "language",
            "Language of the sheets",
            "Sprache der Blätter",
            ParamKind::Choice(&LANGUAGES),
            Fallback::Optional,
        ),
        crate::building::STAGE,
    ],
)];

/// The number of a sheet, by its page and how many there are.
pub(crate) fn number_of([page, count]: [usize; 2]) -> String {
    format!("{page} / {count}")
}

/// Numbers the plans of a permit from the first to the last one.
pub(crate) fn number_all(plans: &mut [(String, Request, PlanInput)]) {
    let sheets: Vec<_> = (0..plans.len()).map(|at| at..at + 1).collect();
    number_sheets(plans, &sheets);
}

/// The same for sheets with these plans on them.
pub(crate) fn number_sheets(plans: &mut [(String, Request, PlanInput)], sheets: &[Range<usize>]) {
    let count = sheets.len();
    for (at, (_, request, input)) in plans.iter_mut().enumerate() {
        let sheet = sheets.iter().position(|sheet| sheet.contains(&at));
        let page = [sheet.map_or(0, |sheet| sheet + 1), count];
        request.number = number_of(page);
        input.number = number_of(page);
        if let Some(ask) = &mut request.permit {
            ask.page = page;
        }
        if let Some(sheet) = &mut input.permit {
            sheet.page = Some(page);
        }
    }
}

/// What was asked for, kept with the printed plan.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct PermitAsk {
    #[serde(default, skip_serializing_if = "crate::building::Stage::is_change")]
    pub stage: crate::building::Stage,
    show: Show,
    pub scale: f64,
    text: f64,
    /// Over the finished floor of the ground storey.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ground: Option<f64>,
    /// What is cut is one body with all its layers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    closed: bool,
    /// Lengths are written in metres and centimetres.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    metres: bool,
    /// Which sheet of how many it is.
    page: [usize; 2],
}

impl PermitAsk {
    /// Only for a detail of a ground plan whose walls are shown as they are built: whether somebody chose its layers, so
    /// that it stays so when the walls of its set are closed. A ground plan itself goes by what it says of the walls.
    pub(crate) fn keep_built(&mut self, keeps: bool) {
        self.closed = keeps;
    }

    pub(crate) fn is_elevation(&self) -> bool {
        matches!(self.show, Show::Elevation(_))
    }

    /// Whether both are elevations, sections or ground plans.
    pub(crate) fn is_like(&self, other: &Self) -> bool {
        std::mem::discriminant(&self.show) == std::mem::discriminant(&other.show)
    }
}

/// What a sheet with these plans of a kind is called: "Elevations", and "Elevations: front, right" if others of that
/// kind were asked for that are not on it.
pub(crate) fn name_together(
    own: &[(String, Request, PlanInput)],
    asked: &[Option<PermitAsk>],
) -> String {
    let Some((_, first, _)) = own.first() else {
        return String::new();
    };
    let Some(ask) = first.permit.filter(|_| own.len() > 1) else {
        return first.name.clone();
    };
    let alike = asked.iter().flatten().filter(|other| other.is_like(&ask));
    let is_all = alike.count() == own.len();
    let names = own.iter().map(|(_, request, _)| request.name.clone());
    name_of_sheet(&ask, names.collect(), first.german, is_all)
}

/// The name of a sheet with all elevations, all sections or all ground plans.
pub(crate) fn is_name_of_all(name: &str) -> bool {
    let words = MANY.iter().flatten();
    words.into_iter().any(|(many, ..)| *many == name)
}

/// In German and in English: what many of a kind are called, and what stands before and after the name of a single one.
/// First elevations, then sections, then ground plans.
static MANY: [[(&str, &str, &str); 3]; 2] = [
    [
        ("Ansichten", "Ansicht ", ""),
        ("Schnitte", "", ""),
        ("Grundrisse", "Grundriss ", ""),
    ],
    [
        ("Elevations", "", " elevation"),
        ("Sections", "", ""),
        ("Ground plans", "Ground plan ", ""),
    ],
];

/// What a sheet is called on which plans like this one with these names are.
pub(crate) fn name_of_sheet(
    ask: &PermitAsk,
    names: Vec<String>,
    german: bool,
    is_all: bool,
) -> String {
    let [of_german, of_english] = &MANY;
    let [elevations, sections, grounds] = if german { of_german } else { of_english };
    let (many, before, after) = match ask.show {
        Show::Elevation(_) => *elevations,
        Show::Section { .. } => *sections,
        Show::Ground { .. } => *grounds,
    };
    if is_all {
        return many.to_owned();
    }
    if let [only] = names.as_slice() {
        return only.clone();
    }
    let names = names.into_iter().map(|name| {
        let name = name.strip_prefix(before).unwrap_or(&name);
        let name = name.strip_suffix(after).unwrap_or(name);
        if after.is_empty() {
            name.to_owned()
        } else {
            name.to_lowercase()
        }
    });
    let names = in_runs(names.collect(), german).join(", ");
    if german {
        format!("{many} {names}")
    } else {
        format!("{many}: {names}")
    }
}

/// Three names or more that count on, such as those of storeys, as one: "Storey 1 to 12".
fn in_runs(names: Vec<String>, german: bool) -> Vec<String> {
    let counted = |name: &str| {
        let word = name.trim_end_matches(|own: char| own.is_ascii_digit());
        let number: u32 = name.strip_prefix(word)?.parse().ok()?;
        Some((word.to_owned(), number))
    };
    let follows = |a: &String, b: &String| {
        let both = counted(a).zip(counted(b));
        both.is_some_and(|(a, b)| a.0 == b.0 && a.1.checked_add(1) == Some(b.1))
    };
    let runs = names.chunk_by(follows);
    let runs = runs.flat_map(|run| match run {
        [first, _, .., last] => {
            let last = counted(last).map_or_else(String::new, |(_, number)| number.to_string());
            let to = if german { "bis" } else { "to" };
            vec![format!("{first} {to} {last}")]
        }
        few => few.to_vec(),
    });
    runs.collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Show {
    Elevation(Side),
    Section {
        across: bool,
    },
    /// A ground plan; with the lines of the sections, if they are among the plans.
    Ground {
        sections: bool,
    },
}

/// From where one looks at the house, as it lies on the ground plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Side {
    Front,
    Back,
    Left,
    Right,
}

impl Side {
    const ALL: [Self; 4] = [Self::Front, Self::Back, Self::Left, Self::Right];

    /// As they stand together on a sheet: in the order of a walk around the house.
    const AROUND: [Self; 4] = [Self::Front, Self::Right, Self::Back, Self::Left];

    /// The way from the house to the viewer.
    fn toward(self, lie: Lie) -> DVec2 {
        match self {
            Self::Front => -lie.up,
            Self::Back => lie.up,
            Self::Left => -lie.right,
            Self::Right => lie.right,
        }
    }

    fn name(self, german: bool) -> &'static str {
        match (self, german) {
            (Self::Front, true) => "Ansicht vorn",
            (Self::Back, true) => "Ansicht hinten",
            (Self::Left, true) => "Ansicht links",
            (Self::Right, true) => "Ansicht rechts",
            (Self::Front, false) => "Front elevation",
            (Self::Back, false) => "Rear elevation",
            (Self::Left, false) => "Left elevation",
            (Self::Right, false) => "Right elevation",
        }
    }

    /// What the elevation is called: after the point of the compass if the project says where north is.
    fn title(self, lie: Lie, north: Option<f64>, german: bool) -> String {
        match north {
            Some(north) => by_compass(self.toward(lie), north, german),
            None => self.name(german).to_owned(),
        }
    }
}

/// The name of the side of a house that faces this way, by the points of the compass. `north` counts in degrees clockwise
/// from the Y axis.
fn by_compass(toward: DVec2, north: f64, german: bool) -> String {
    let turn = toward.x.atan2(toward.y).to_degrees() - north;
    let point = (turn / 45.0).round().rem_euclid(8.0);
    let names = if german {
        [
            "Nord", "Nordost", "Ost", "Südost", "Süd", "Südwest", "West", "Nordwest",
        ]
    } else {
        [
            "North",
            "North-east",
            "East",
            "South-east",
            "South",
            "South-west",
            "West",
            "North-west",
        ]
    };
    let name = names.get(point as usize).copied().unwrap_or_default();
    if german {
        format!("Ansicht {name}")
    } else {
        format!("{name} elevation")
    }
}

/// Heights nearer to each other than this have one mark, in mm: as metres they show every whole millimetre.
fn same(figures: Figures) -> f64 {
    match figures {
        Figures::Millimetres => SAME,
        Figures::Metres => 0.5,
    }
}

/// A height as it stands on the sheet, in metres; as `figures` say with the millimetres.
fn height_text(value: f64, figures: Figures, language: Language) -> String {
    let is_zero = value.abs() < same(figures);
    let sign = if is_zero {
        "±"
    } else if value > 0.0 {
        "+"
    } else {
        "–"
    };
    let value = if is_zero { 0.0 } else { value.abs() };
    match figures {
        Figures::Millimetres => format!("{sign}{}", number(value / 1000.0, 2, language)),
        Figures::Metres => {
            let language = language_of(language == Language::German);
            format!("{sign}{}", metres(value, language))
        }
    }
}

fn degrees(angle: f64, german: bool) -> String {
    format!("{}°", length(angle.to_degrees(), german))
}

/// The recipe with its outermost battens, which carry the cladding or the covering, as a closed layer. None if there is
/// nothing to change.
fn closed(recipe: &Recipe) -> Option<Recipe> {
    let is_batten = |layer: &Layer| {
        matches!(
            layer.role,
            LayerRole::BattensHorizontal | LayerRole::BattensVertical
        )
    };
    let close = |layers: &mut Vec<Layer>| {
        let last = layers.last_mut().filter(|layer| is_batten(layer));
        last.map(|layer| layer.role = LayerRole::Panel).is_some()
    };
    match recipe {
        Recipe::Walls(plan) => {
            let mut plan = plan.clone();
            let mut any = false;
            for wall in &mut plan.set.walls {
                any |= close(&mut wall.layers);
            }
            any.then_some(Recipe::Walls(plan))
        }
        Recipe::Roof(plan) => {
            let mut plan = plan.clone();
            for dormer in &mut plan.dormers {
                close(&mut dormer.layers);
            }
            let above = &mut plan.layers.above;
            if above.is_empty() {
                above.push(Layer::new("", COVERING, "", LayerRole::Panel));
            }
            close(above);
            Some(Recipe::Roof(plan))
        }
        _ => None,
    }
}

pub(crate) fn walls_of(doc: &Doc) -> Vec<&Wall> {
    let recipes = doc.constructions.iter().map(|own| &own.recipe);
    let walls = recipes.filter_map(|recipe| match recipe {
        Recipe::Walls(plan) => Some(&plan.set.walls),
        _ => None,
    });
    walls.flatten().collect()
}

fn floors_of(doc: &Doc) -> Vec<&FloorPlan> {
    let recipes = doc.constructions.iter().map(|own| &own.recipe);
    let floors = recipes.filter_map(|recipe| match recipe {
        Recipe::Floor(floor) => Some(floor.as_ref()),
        _ => None,
    });
    floors.collect()
}

/// ±0.00: the finished floor of the ground storey.
fn zero_of(storeys: &[Storey]) -> f64 {
    ground_storey(storeys).map_or(0.0, |own| own.floor)
}

/// The largest one first.
fn roofs_of(doc: &Doc) -> Vec<Covered<'_>> {
    let recipes = doc.constructions.iter().map(|own| &own.recipe);
    let plans = recipes.filter_map(|recipe| match recipe {
        Recipe::Roof(plan) => Some(plan.as_ref()),
        _ => None,
    });
    let roofs = plans.filter_map(|plan| {
        let roof = plan.roof().ok()?;
        let covering = plan.layers.above.iter().map(|layer| layer.thickness).sum();
        Some(Covered {
            plan,
            area: roof.surfaces.iter().map(|surface| surface.area()).sum(),
            roof,
            covering,
        })
    });
    let mut roofs: Vec<Covered<'_>> = roofs.collect();
    roofs.sort_by(|a, b| b.area.total_cmp(&a.area));
    roofs
}

/// How the house lies, if anything is built.
fn lie_of(doc: &Doc) -> Option<Lie> {
    let (walls, roofs) = (walls_of(doc), roofs_of(doc));
    if !(walls.is_empty() && roofs.is_empty()) {
        return Some(lie_among(&walls, &roofs));
    }
    let is_there = doc.model.elements().next().is_some();
    is_there.then(|| timbers::loose_lie(doc))
}

/// How a house with these walls lies, or with these roofs if it has no walls.
fn lie_among(walls: &[&Wall], roofs: &[Covered<'_>]) -> Lie {
    if !walls.is_empty() {
        return Lie::along(walls);
    }
    let eaves = roofs.iter().flat_map(|own| &own.roof.lines);
    let eaves = eaves.filter(|line| line.kind == LineKind::Eaves);
    let ways = eaves.map(|line| (line.end - line.start).truncate());
    let longest = ways.max_by(|a, b| a.length().total_cmp(&b.length()));
    let way = longest.and_then(|way| way.try_normalize());
    let way = way.unwrap_or(DVec2::X);
    let turned = [way, way.perp(), -way, -way.perp()].into_iter();
    Lie::to(turned.max_by(|a, b| a.x.total_cmp(&b.x)).unwrap_or(way))
}

impl Session {
    fn sheet_permit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let format = Format::of(&path)?;
        let (language, german) = self.plan_language(args);
        let asked = Asked::of(args, german)?;
        let plans = self.permit_plans(&asked)?;
        let count = plans.wanted.len();
        let requests = (1..).zip(plans.wanted).map(|(at, wanted)| {
            let request = asked.request(&wanted, [at, count]);
            (wanted.key, request)
        });
        let requests = requests.collect();
        let mut outcome = self.print_plans(requests, &path, format, Print::of(args, language))?;
        outcome.notes.extend(plans.notes);
        Ok(outcome)
    }

    /// Where north is, in degrees clockwise from the Y axis, if the project says so.
    fn north(&self) -> Option<f64> {
        self.history.state().project.north
    }

    /// Whether a plumb plane there goes through any part.
    fn is_met(doc: &Doc, at: DVec2, toward: DVec2) -> bool {
        let place = at.dot(toward);
        let mut all = doc.model.elements();
        all.any(|(_, element)| {
            let own = box_along(element, toward.perp(), toward);
            own.is_some_and(|own| own.min.y < place - 0.01 && place + 0.01 < own.max.y)
        })
    }

    /// How far down the finished parts reach, if that is below this height. A blank says too much: the strings of a stair
    /// are cut off at the floor.
    fn reach_below(&self, doc: &Doc, height: f64) -> Option<f64> {
        let lows = self.with_engine(|engine| {
            engine.wait_for_plan();
            let plan = engine.plan().filter(|_| engine.plan_is_current())?;
            let geometry = engine.geometry();
            let below = plan
                .parts
                .iter()
                .filter(|part| part.around.is_some_and(|blank| blank.min.z < height - SAME));
            let lows = below.filter_map(|part| {
                let element = doc.model.element(part.id)?;
                let done = match engine.evaluated(&part.key) {
                    Some(done) => std::sync::Arc::clone(done),
                    None => guarded(|| geometry.evaluate(&part.part)).ok()?.into(),
                };
                let bounds = guarded(|| geometry.bounds(&done.solid, &element.frame)).ok()?;
                Some(bounds.min.z)
            });
            lows.reduce(f64::min)
        });
        lows.flatten().filter(|low| *low < height - SAME)
    }

    /// The bounds of each storey in plan, using the same walls and rooms as a permit.
    pub(crate) fn storey_footprints(
        &self,
        doc: &Doc,
        lie: Lie,
    ) -> Vec<(crate::plan_sheets::Scope, Areas)> {
        self.storeys_on(doc, &[], lie)
            .into_iter()
            .map(|storey| (storey.scope, storey.inside))
            .collect()
    }

    /// The storeys from the lowest one up, with their finished floors.
    fn storeys_on(&self, doc: &Doc, floors: &[&FloorPlan], lie: Lie) -> Vec<Storey> {
        let rooms = rooms_of(doc, false);
        let all = storeys_of(doc).into_iter();
        let all = all.filter_map(|(name, scope)| {
            let parts = scope.parts_in(doc);
            let own = doc.walls_among(&parts);
            let timber = doc.timber_prints_among(|| parts);
            let foot = Level::of_all(&own, &timber, lie).first()?.foot;
            let walls = own.iter().map(|wall| WallKey::Wall(wall.id.0));
            let walls = walls.chain(timber.iter().map(|wall| wall.key)).collect();
            let mut inside = Areas::default();
            // The rooms by the foot that most of the walls around them have.
            let mut parts: Vec<(f64, Areas)> = Vec::new();
            for room in rooms.between(&scope) {
                inside = inside.with(&room.outline);
                let around = own.iter().copied();
                let around = around.filter(|wall| room.walls.contains(&WallKey::Wall(wall.id.0)));
                let around: Vec<&Wall> = around.collect();
                let foot = if timber.iter().any(|wall| room.walls.contains(&wall.key)) {
                    room.foot
                } else {
                    Level::of(&around, lie)
                        .first()
                        .map_or(room.foot, |own| own.foot)
                };
                match parts.iter_mut().find(|(own, _)| (own - foot).abs() < 1.0) {
                    Some((_, area)) => *area = area.with(&room.outline),
                    None => parts.push((foot, room.outline.clone())),
                }
            }
            let has_rooms = !inside.is_empty();
            if !has_rooms {
                inside = if timber.is_empty() {
                    House::around(&own)
                } else {
                    let ordinary = House::around(&own).rings().into_iter().flatten();
                    let framed = timber
                        .iter()
                        .flat_map(|wall| wall.layers.iter().flatten().copied());
                    let corners = hull(ordinary.chain(framed).collect());
                    Areas::of([corners.as_slice()])
                };
                parts = vec![(foot, inside.clone())];
            }
            let heads = own.iter().map(|wall| wall.base + wall.highest());
            let heads = heads.chain(timber.iter().map(|wall| wall.base + wall.height));
            Some(Storey {
                name,
                scope,
                key: format!("storey-{}", boundary_key(&walls)),
                foot,
                floor: finished(floors, foot, &inside).unwrap_or(foot),
                floors: OwnFloors::of(floors, parts),
                head: heads.fold(f64::MAX, f64::min),
                area: inside.area(),
                inside,
                has_rooms,
            })
        });
        all.collect()
    }

    /// The height in the world that the sheets of a permit call ±0.00.
    pub(crate) fn permit_zero(&self, stage: crate::building::Stage) -> Option<f64> {
        let original = self.history.state();
        let doc = original.at_stage(stage);
        self.permit_house(&doc, stage.is_change())
            .map(|house| house.zero)
    }

    /// A change plan can still show the demolition when nothing will be left standing.
    fn permit_house<'a>(&'a self, staged: &'a Doc, change: bool) -> Option<House<'a>> {
        self.house_of(staged)
            .or_else(|| self.house_of(self.history.state()).filter(|_| change))
    }

    /// Looks at the whole house, or at the single timbers and panels if there are neither walls nor roofs; none if there is
    /// nothing at all.
    fn house_of<'a>(&self, doc: &'a Doc) -> Option<House<'a>> {
        let (walls, roofs) = (walls_of(doc), roofs_of(doc));
        let recipes = || doc.constructions.iter().map(|own| &own.recipe);
        let windows = recipes().filter_map(|recipe| match recipe {
            Recipe::Walls(plan) => Some(&plan.set.openings),
            _ => None,
        });
        let windows = windows.flatten();
        let timber = doc.timber_prints_among(|| Scope::All.parts_in(doc));
        if walls.is_empty() && roofs.is_empty() && timber.is_empty() {
            return self.loose_house(doc);
        }
        let floors = floors_of(doc);
        let mut slopes = Vec::new();
        for (at, own) in roofs.iter().enumerate() {
            slopes.extend(Slope::all_of(at, own));
        }
        let lie = if timber.is_empty() || !walls.is_empty() || !roofs.is_empty() {
            lie_among(&walls, &roofs)
        } else {
            Lie::along_all(&walls, &timber)
        };
        let storeys = self.storeys_on(doc, &floors, lie);
        let zero = zero_of(&storeys);
        let of_walls = walls.iter().flat_map(|wall| {
            let out = inward(wall) * wall.thickness();
            [wall.start, wall.end, wall.start + out, wall.end + out]
        });
        let of_roofs = roofs.iter().flat_map(|own| &own.roof.surfaces);
        let of_roofs = of_roofs.flat_map(|own| own.polygon.iter().map(|at| at.truncate()));
        let points: Vec<DVec2> = if walls.is_empty() && timber.is_empty() {
            of_roofs.collect()
        } else {
            let from_timber = timber
                .iter()
                .flat_map(|wall| wall.layers.iter().flatten().copied());
            of_walls.chain(from_timber).collect()
        };
        let points = points.into_iter().map(|at| lie.flat(at));
        let bounds = points.fold((DVec2::MAX, DVec2::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        let lows = timbers::built_in(doc).filter_map(|(_, element)| Some(element.bounds()?.min.z));
        let lowest = lows.reduce(f64::min);
        let feet = walls.iter().map(|wall| wall.base).reduce(f64::min);
        Some(House {
            doc,
            lie,
            windows: windows.collect(),
            roofs,
            slopes,
            buildings: House::buildings_of(&walls, &floors),
            walls,
            floors,
            storeys,
            flight: Self::longest_flight(doc),
            zero,
            lowest: lowest.or(feet).unwrap_or(zero),
            bounds,
            loose: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storeys_that_count_on_are_one_name() {
        let cases: [(&[&str], &str); 4] = [
            (
                &["Geschoss 1", "Geschoss 2", "Geschoss 3"],
                "Geschoss 1 bis 3",
            ),
            (&["Geschoss 13", "Geschoss 14"], "Geschoss 13, Geschoss 14"),
            (
                &["KG", "EG 1", "EG 2", "EG 3", "OG 4"],
                "KG, EG 1 bis 3, OG 4",
            ),
            (
                &["EG", "1. OG", "2. OG", "3. OG"],
                "EG, 1. OG, 2. OG, 3. OG",
            ),
        ];
        for (names, wanted) in cases {
            let names = names.iter().map(|name| (*name).to_owned());
            assert_eq!(super::in_runs(names.collect(), true).join(", "), wanted);
        }
    }

    /// The front looks along -Y. If north is turned clockwise by 30 degrees, that is 150 degrees from north and nearer to
    /// 135 than to 180; with north along +X it is 90 degrees.
    #[test]
    fn a_side_is_called_after_the_point_of_the_compass_it_looks_to() {
        for (toward, north, name) in [
            (DVec2::NEG_Y, 0.0, "Ansicht Süd"),
            (DVec2::X, 0.0, "Ansicht Ost"),
            (DVec2::NEG_Y, 30.0, "Ansicht Südost"),
            (DVec2::NEG_Y, 90.0, "Ansicht Ost"),
            (DVec2::Y, -20.0, "Ansicht Nord"),
        ] {
            assert_eq!(by_compass(toward, north, true), name, "{toward} {north}");
        }
    }
}
