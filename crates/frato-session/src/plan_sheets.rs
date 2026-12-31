//! Plans: `sheet.plan` draws the chosen parts together on paper, `sheet.plans` one plan for each
//! assembly, group or wall. What a plan shows is in `docs/specs/plans.md`, what the session fills in
//! is at the top of `frato_drawing::plan`.
//!
//! # Whether a printed plan is still right
//!
//! Printing a plan records what it was drawn from (which parts, which views) and its fingerprint in
//! the document, under the name of the plan, as one step of undo, in the same way as the sheets of
//! parts (see `sheets.rs`). `sheet.check` draws every recorded plan again, without paper, and
//! compares the fingerprints.

pub(crate) mod added;
mod boards;
mod coverage;
pub(crate) mod drawing_list;
mod input;
pub(crate) use input::feature_part;
mod layout;
pub(crate) mod look;
mod printing;
pub(crate) mod renew;
mod stands;

pub(crate) use boards::{FEWEST, THICKEST};
pub(crate) use printing::{
    For, is_overview, lists_behind, none_drawn, on_the_best_paper, said_undrawn,
};
pub(crate) use stands::{Stands, said_gone};

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
    ParamSpec, plural,
};
use frato_drawing::{Language, PlanInput};
use frato_geom::DVec3;
use frato_lists::natural_cmp;
use frato_timber::{ElementId, MAX_COORDINATE};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::building::without_plan;
use crate::commands::refused;
use crate::drawings::fasteners::Ask as Fasteners;
use crate::element_numbers::in_order;
use crate::elements::BuiltElement;
use crate::ground_plan::GroundAsk;
use crate::loads::LoadAsk;
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::permit::{PermitAsk, Shared};
use crate::recipe::Recipe;
use crate::session::Session;
use crate::sheets::{Format, LANGUAGES, ORIENTATION, PAPERS, Print};
use crate::specs::{ELEMENTS, choice, p, spec, t};
use crate::storey_names::{IN_STOREY, storeys};
use coverage::element_plan;
use coverage::plan_name;
use look::LookAsk;
use printing::Item;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "sheet.plan" => session.sheet_plan(args),
        "sheet.plans" => session.sheet_plans(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

/// One side to look from, with the words that somebody types for it beside those of the list.
pub(crate) const fn side(
    key: &'static str,
    en: &'static str,
    de: &'static str,
    also: &'static [&'static str],
) -> Choice {
    Choice {
        also,
        ..choice(key, en, de)
    }
}

static VIEWS: [Choice; 11] = [
    choice(
        "auto",
        "Fitting views (looks at the parts)",
        "Passende Ansichten (nach den Teilen)",
    ),
    choice(
        "truss",
        "Truss: front and section",
        "Binder: Vorderansicht und Schnitt",
    ),
    choice(
        "wall",
        "Wall: front, top and side section",
        "Wand: Vorderansicht, Draufsicht und Seitenschnitt",
    ),
    choice(
        "floor",
        "Floor: top and two sections",
        "Decke: Draufsicht und zwei Schnitte",
    ),
    choice(
        "house",
        "House: top and four sides",
        "Haus: Draufsicht und vier Seiten",
    ),
    side("isometric", "Isometric view", "Isometrie", &["iso"]),
    side("top", "From above", "Von oben", &["oben", "draufsicht"]),
    side(
        "front",
        "From the front",
        "Von vorn",
        &["vorn", "vorne", "von vorne", "vorderansicht"],
    ),
    side(
        "back",
        "From behind",
        "Von hinten",
        &["hinten", "rückansicht"],
    ),
    side("left", "From the left", "Von links", &["links"]),
    side("right", "From the right", "Von rechts", &["rechts"]),
];

static LAYERS: [Choice; 5] = [
    choice(
        "framing",
        "Framing only; the layers (sheathing, battens) on a plan of their own",
        "Nur das Ständerwerk; die Schichten (Beplankung, Latten) auf einem eigenen Plan",
    ),
    Choice {
        also: &["schichten"],
        ..choice(
            "layers",
            "Only the layers: the outside seen from outside, the inside from inside",
            "Nur die Schichten: außen von außen gesehen, innen von innen",
        )
    },
    Choice {
        also: &["außen"],
        ..choice(
            "outside",
            "Only the outer layers",
            "Nur die äußeren Schichten",
        )
    },
    Choice {
        also: &["innen"],
        ..choice(
            "inside",
            "Only the inner layers",
            "Nur die inneren Schichten",
        )
    },
    Choice {
        also: &["alles"],
        ..choice(
            "all",
            "Framing and layers together",
            "Ständerwerk und Schichten zusammen",
        )
    },
];

static BY: [Choice; 4] = [
    choice(
        "assembly",
        "Each element of the element list and each assembly",
        "Jedes Element der Elementliste und jede Baugruppe",
    ),
    choice("group", "Each group", "Jede Gruppe"),
    choice("storey", "Each storey", "Jedes Geschoss"),
    choice(
        "construction",
        "Each construction (walls that belong together)",
        "Jede Konstruktion (zusammengehörige Wände)",
    ),
];

pub(crate) const PLAN_VIEWS: ParamSpec = p(
    "views",
    "Views: a set or single views",
    "Ansichten: ein Satz oder einzelne",
    ParamKind::Choices(&VIEWS),
    Fallback::Optional,
);

pub(crate) const PLAN_LAYERS: ParamSpec = p(
    "layers",
    "What of a wall goes on the plan",
    "Inhalt einer Wand im Plan",
    ParamKind::Choice(&LAYERS),
    Fallback::Text("framing"),
);

pub(crate) const SECTION: ParamSpec = p(
    "section",
    "Extra section: {\"at\": point, \"toward\": direction or front, back, left, right, top, bottom}",
    "Zusätzlicher Schnitt: „at“ ein Punkt, „toward“ eine Richtung oder front, back, left, right, top, bottom",
    ParamKind::Object,
    Fallback::Optional,
);

const FILE: ParamSpec = p(
    "path",
    "File (.pdf, .svg or .dxf)",
    "Datei (.pdf, .svg oder .dxf)",
    ParamKind::Path,
    Fallback::Required,
);

pub(crate) const SECTION_DEPTH: ParamSpec = p(
    "depth",
    "Depth of the section",
    "Tiefe des Schnitts",
    ParamKind::Length,
    Fallback::Optional,
);

pub(crate) const PAPER: ParamSpec = p(
    "paper",
    "Paper",
    "Papier",
    ParamKind::Choice(&PAPERS),
    Fallback::Optional,
);

pub(crate) const HIDDEN: ParamSpec = p(
    "hidden",
    "Draw hidden edges",
    "Verdeckte Kanten zeichnen",
    ParamKind::Flag,
    Fallback::Flag(false),
);

pub(crate) const PLAN_NAME: ParamSpec = p(
    "name",
    "Name of the plan",
    "Name des Plans",
    ParamKind::Text,
    Fallback::Optional,
);

pub(crate) const SHEET_LANGUAGE: ParamSpec = p(
    "language",
    "Language of the sheet",
    "Sprache des Blatts",
    ParamKind::Choice(&LANGUAGES),
    Fallback::Optional,
);

pub(crate) const BORES: ParamSpec = p(
    "bores",
    "Dimension the bores along each view",
    "Bohrungen in Blickrichtung vermaßen",
    ParamKind::Flag,
    Fallback::Flag(false),
);

static SPECS: &[CommandSpec] = &[
    spec(
        "sheet.plan",
        t("plansheet", "übersicht"),
        t("Plan", "Übersicht"),
        t(
            "Draws the parts together to scale, with part numbers, dimensions, sections and a part list, as PDF, SVG or DXF.",
            "Zeichnet die Hölzer zusammen im Maßstab mit Positionsnummern, Maßen, Schnitten und Stückliste, als PDF, SVG oder DXF.",
        ),
        CommandGroup::List,
        None,
        &[
            ELEMENTS,
            FILE,
            PLAN_VIEWS,
            SECTION,
            SECTION_DEPTH,
            PAPER,
            ORIENTATION,
            PLAN_LAYERS,
            HIDDEN,
            BORES,
            PLAN_NAME,
            SHEET_LANGUAGE,
        ],
    ),
    spec(
        "sheet.plans",
        t("allplans", "pläne"),
        t("All plans", "Alle Pläne"),
        t(
            "Draws one plan for each element and assembly, group, storey or wall, in one PDF, with its name and number in the title. If something is chosen, only for that.",
            "Zeichnet einen Plan je Element und Baugruppe, Gruppe, Geschoss oder Wand, in einem PDF, mit Name und Nummer im Schriftfeld. Ist etwas gewählt, nur dafür.",
        ),
        CommandGroup::List,
        None,
        &[
            p(
                "by",
                "One plan for each",
                "Ein Plan je",
                ParamKind::Choice(&BY),
                Fallback::Text("assembly"),
            ),
            IN_STOREY,
            FILE,
            PLAN_VIEWS,
            PAPER,
            ORIENTATION,
            PLAN_LAYERS,
            HIDDEN,
            BORES,
            ELEMENTS,
            p(
                "language",
                "Language of the sheets",
                "Sprache der Blätter",
                ParamKind::Choice(&LANGUAGES),
                Fallback::Optional,
            ),
        ],
    ),
];

/// Most plans kept in a document.
const MOST_PLANS: usize = 10_000;
/// Most plans one `sheet.plans` draws.
const MOST_AT_ONCE: usize = 500;
/// Of more plans than this one hears how many they are before they are drawn.
const MANY: usize = 20;
/// Longest key of a plan, in characters.
const MAX_KEY: usize = 200;

/// What a printed plan was drawn from, and what it looked like.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct PrintedPlan {
    pub fingerprint: String,
    pub request: Value,
    /// The paper of a plan for a permit and how it lies, as the parameters call them, if somebody chose them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<String>,
}

pub(crate) fn plans_to_file(plans: &BTreeMap<String, PrintedPlan>) -> Value {
    if plans.is_empty() {
        return Value::Null;
    }
    let map: serde_json::Map<String, Value> = plans
        .iter()
        .filter_map(|(key, plan)| Some((key.clone(), serde_json::to_value(plan).ok()?)))
        .collect();
    Value::Object(map)
}

/// What can be read; the rest, and anything beyond the limits, is dropped.
pub(crate) fn plans_from_file(value: &Value) -> BTreeMap<String, PrintedPlan> {
    let Some(map) = value.as_object() else {
        return BTreeMap::new();
    };
    map.iter()
        .filter(|(key, _)| key.chars().count() <= MAX_KEY)
        .filter_map(|(key, item)| Some((key.clone(), PrintedPlan::deserialize(item).ok()?)))
        .filter(|(_, plan)| plan.fingerprint.len() <= 64)
        .take(MOST_PLANS)
        .collect()
}

/// What `sheet.plans` draws.
struct WantedPlans {
    requests: Vec<(String, Request)>,
    said: Option<Message>,
    /// Names left out because one run draws no more.
    more: Vec<String>,
}

/// Which parts a plan is made of.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "by", content = "of", rename_all = "snake_case")]
pub(crate) enum Scope {
    /// All production parts.
    All,
    Ids(Vec<u64>),
    Assembly(u64),
    /// An element of a wall, a floor or a roof, by its key, or a whole wall or floor.
    Element(String),
    Construction(u64),
    Group(String),
    Storey(String),
    /// The storey of this number from below, where nobody named it.
    Level(usize),
    /// Loose timbers and parts of constructions that are in no storey, though others are.
    NoStorey,
    /// The sheet of this element and of those that are equal to it.
    Part(u64),
}

impl Scope {
    /// The storey that nobody named of a kept plan if it is gone: nothing is in it.
    pub(crate) const NO_LEVEL: Self = Self::Level(usize::MAX);
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct SectionAsk {
    at: [f64; 3],
    /// Where the viewer stands, as a direction; without it, along the length of the parts.
    #[serde(default)]
    toward: Option<[f64; 3]>,
    #[serde(default)]
    depth: Option<f64>,
    /// With it the slab is a box, only for `sheet.view`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    across: Option<Across>,
}

/// How far a box reaches beside its point `at`, half to each side.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Across {
    /// The way of the width. The height goes square to it and to the direction of the section.
    right: [f64; 3],
    width: f64,
    height: f64,
}

/// Which parts of a wall a plan shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Layers {
    /// The studs, plates, headers and sills; sheets and battens stay out.
    #[default]
    Framing,
    /// The layers outside of the framing, seen from outside.
    Outside,
    /// The layers inside of the framing, seen from inside.
    Inside,
    /// Both of the above; only a question, never a plan.
    Cladding,
    All,
}

/// Everything that is needed to draw a plan again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Request {
    pub name: String,
    pub number: String,
    pub scope: Scope,
    // Only while printing. The tag on the stamp, not a new file key, remembers this.
    #[serde(skip)]
    live: bool,
    pub views: Vec<String>,
    /// The one view of `sheet.view`, instead of `views`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    look: Option<LookAsk>,
    #[serde(default)]
    section: Option<SectionAsk>,
    /// Only the view with this key, of all that `views` and the rest come to. For a view that was added to a kept plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    only: Option<String>,
    #[serde(default)]
    hidden: bool,
    /// The round holes along the views get dimensions.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    bores: bool,
    /// How bolts, screws and steel parts are shown.
    #[serde(default, skip_serializing_if = "Fasteners::is_plain")]
    pub fasteners: Fasteners,
    /// Only "rows" is written. Absent for prints and plans without sheathing rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheathing: Option<String>,
    #[serde(default)]
    layers: Layers,
    pub german: bool,
    /// It is a level section of a storey, see `ground_plan.rs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<GroundAsk>,
    /// It is one of the plans of a building permit, see `permit.rs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permit: Option<PermitAsk>,
    /// It shows a load of the load plan, see `loads.rs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load: Option<LoadAsk>,
    /// What a kept plan stands on, see `stands.rs`. The others find it out each time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stands: Option<Stands>,
}

impl Request {
    /// A ground plan.
    pub fn ground(
        name: String,
        number: String,
        scope: Scope,
        german: bool,
        ask: GroundAsk,
    ) -> Self {
        Self {
            name,
            number,
            scope,
            views: Vec::new(),
            look: None,
            section: None,
            only: None,
            hidden: false,
            bores: false,
            fasteners: Fasteners::default(),
            sheathing: None,
            layers: Layers::All,
            german,
            ground: Some(ask),
            permit: None,
            load: None,
            stands: None,
            live: false,
        }
    }

    /// One of the plans of a building permit; with `ground` it is a ground plan.
    pub fn permit(
        name: String,
        number: String,
        scope: Scope,
        german: bool,
        ask: PermitAsk,
        ground: Option<GroundAsk>,
    ) -> Self {
        Self {
            name,
            number,
            scope,
            views: Vec::new(),
            look: None,
            section: None,
            only: None,
            hidden: false,
            bores: false,
            fasteners: Fasteners::default(),
            sheathing: None,
            layers: Layers::All,
            german,
            ground,
            permit: Some(ask),
            load: None,
            stands: None,
            live: false,
        }
    }

    /// A load of the load plan.
    pub fn load(name: String, number: String, german: bool, ask: LoadAsk) -> Self {
        Self {
            name,
            number,
            scope: Scope::Ids(Vec::new()),
            views: Vec::new(),
            look: None,
            section: None,
            only: None,
            hidden: false,
            bores: false,
            fasteners: Fasteners::default(),
            sheathing: None,
            layers: Layers::All,
            german,
            ground: None,
            permit: None,
            load: Some(ask),
            stands: None,
            live: false,
        }
    }

    /// The sheet of a single part.
    pub fn part(name: String, german: bool, id: u64) -> Self {
        Self {
            name,
            number: String::new(),
            scope: Scope::Part(id),
            views: Vec::new(),
            look: None,
            section: None,
            only: None,
            hidden: false,
            bores: false,
            fasteners: Fasteners::default(),
            sheathing: None,
            layers: Layers::Framing,
            german,
            ground: None,
            permit: None,
            load: None,
            stands: None,
            live: false,
        }
    }

    pub fn language(&self) -> frato_command::Language {
        if self.german {
            frato_command::Language::German
        } else {
            frato_command::Language::English
        }
    }
}

fn point3(value: &Value) -> Option<[f64; 3]> {
    let list = value.as_array()?;
    let [x, y, z] = list.as_slice() else {
        return None;
    };
    let all = [x.as_f64()?, y.as_f64()?, z.as_f64()?];
    all.iter()
        .all(|c| c.is_finite() && c.abs() <= MAX_COORDINATE)
        .then_some(all)
}

/// A direction, or the name of the view that looks from there.
fn direction(value: &Value) -> Option<DVec3> {
    let Value::String(name) = value else {
        let direction = DVec3::from_array(point3(value)?);
        return (direction.length() > 1e-9).then_some(direction);
    };
    Some(match name.as_str() {
        "front" => DVec3::NEG_Y,
        "back" => DVec3::Y,
        "left" => DVec3::NEG_X,
        "right" => DVec3::X,
        "top" => DVec3::Z,
        "bottom" => DVec3::NEG_Z,
        _ => return None,
    })
}

/// The parameter `section`: `at`, and `toward` as a direction or the name of a view.
fn section_ask(
    map: &serde_json::Map<String, Value>,
    depth: Option<f64>,
) -> Result<SectionAsk, CommandError> {
    let wrong = |en: &str, de: &str| bad("section", en.to_owned(), de.to_owned());
    if let Some(key) = map
        .keys()
        .find(|key| !matches!(key.as_str(), "at" | "toward"))
    {
        let key: String = key.chars().take(40).collect();
        return Err(bad(
            "section",
            format!("knows only `at` and `toward`, not `{key}`"),
            format!("kennt nur „at“ und „toward“, nicht „{key}“"),
        ));
    }
    let at = map.get("at").and_then(point3).ok_or_else(|| {
        wrong(
            "needs `at`, a point of three numbers",
            "braucht „at“, einen Punkt aus drei Zahlen",
        )
    })?;
    let toward = match map.get("toward") {
        None => None,
        Some(value) => Some(
            direction(value)
                .ok_or_else(|| {
                    wrong(
                        "`toward` is a direction or front, back, left, right, top or bottom",
                        "„toward“ ist eine Richtung oder front, back, left, right, top oder bottom",
                    )
                })?
                .to_array(),
        ),
    };
    Ok(SectionAsk {
        at,
        toward,
        depth,
        across: None,
    })
}

impl Session {
    pub(crate) fn plan_language(&self, args: &Args) -> (Language, bool) {
        let language = self.sheet_language(args);
        (language, language == Language::German)
    }

    /// The window of which these are parts, if they are of one and of nothing else, with its name.
    fn window_of(&self, ids: &[u64]) -> Option<(u64, String)> {
        let all = &self.history.state().constructions;
        let owners = all.owners();
        let mut own = ids.iter().map(|id| owners.get(&ElementId(*id)));
        let (one, _) = own.next()??;
        let is_one = own.all(|owner| owner.is_some_and(|(id, _)| id == one));
        let window = all.iter().find(|c| c.id == *one)?;
        (is_one && matches!(window.recipe, Recipe::Window(_))).then(|| (*one, window.name.clone()))
    }

    /// The production parts that can be seen, if there are any. Chosen parts that only stayed visible in a view they do
    /// not belong to are not among them.
    fn visible_scope(&self) -> Result<Scope, CommandError> {
        let all = self.plan_scope(&Scope::All);
        let visible: Vec<u64> = all
            .iter()
            .filter(|id| self.visibility.belongs(**id))
            .map(|id| id.0)
            .collect();
        if visible.is_empty() && all.iter().any(|id| !self.visibility.is_hidden(*id)) {
            return Err(refused(
                "The visible production parts do not belong to the view. Show them, then they are drawn too.",
                "Die sichtbaren Teile gehören nicht zur Ansicht. Blende sie ein, dann werden sie mitgezeichnet.",
            ));
        }
        if visible.is_empty() {
            return Err(refused(
                "There is no visible production part to draw.",
                "Es gibt kein sichtbares Teil zum Zeichnen.",
            ));
        }
        let is_all = visible.len() == all.len();
        Ok(if is_all {
            Scope::All
        } else {
            Scope::Ids(visible)
        })
    }

    /// The plan that `sheet.plan` and `drawing.new` are asked for.
    pub(crate) fn asked_plan(&self, args: &Args) -> Result<Request, CommandError> {
        let (_, german) = self.plan_language(args);
        let named: Vec<u64> = args
            .elements("elements")
            .unwrap_or_default()
            .iter()
            .map(|id| id.0)
            .collect();
        let window = self.window_of(&named);
        let scope = if named.is_empty() {
            self.visible_scope()?
        } else {
            // One part is enough to say which window is meant.
            let window = window.as_ref().filter(|_| views_of(args) == ["auto"]);
            window.map_or_else(|| Scope::Ids(named), |(id, _)| Scope::Construction(*id))
        };
        let section = match args.object("section") {
            Some(map) => Some(section_ask(map, args.number("depth"))?),
            None => None,
        };
        if section.is_none() && args.given("depth") {
            return Err(bad("depth", "needs a `section`", "braucht einen „section“"));
        }
        let name = args
            .text("name")
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
            .or(window.map(|(_, name)| name))
            .unwrap_or_else(|| "Plan".to_owned());
        Ok(Request {
            name,
            number: String::new(),
            scope,
            views: views_of(args),
            look: None,
            section,
            only: None,
            hidden: args.flag("hidden") == Some(true),
            bores: args.flag("bores") == Some(true),
            fasteners: Fasteners::default(),
            sheathing: None,
            layers: layers_of(args),
            german,
            ground: None,
            permit: None,
            load: None,
            stands: None,
            live: false,
        })
    }

    fn sheet_plan(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let format = Format::of(&path)?;
        let (language, german) = self.plan_language(args);
        let print = Print::of(args, language);
        let mut request = self.asked_plan(args)?;
        request.live = args.elements("elements").is_none_or(|ids| ids.is_empty());
        let layers = request.layers;
        let key = format!("plan {}", request.name);
        let requests = self.with_layer_plans(vec![(key, request)], layers, german);
        self.print_plans(requests, &path, format, print)
    }

    /// The plans that are made when somebody wants to keep this one, and whether others show the layers of its walls. Of
    /// the layers alone there is a plan for each side.
    pub(crate) fn plans_to_keep(&self, request: Request) -> (Vec<Request>, bool) {
        let (layers, german) = (request.layers, request.german);
        let one = vec![(String::new(), request.clone())];
        let all = self.with_layer_plans(one, layers, german).into_iter();
        let mut all: Vec<Request> = all.map(|(_, request)| request).collect();
        if layers == Layers::Cladding {
            return (all, false);
        }
        let has_others = all.len() > 1;
        all.truncate(1);
        (all, has_others)
    }

    /// What a plan that is kept is drawn from, and what to say about it. Without its solids it does for the fingerprint.
    pub(crate) fn kept_input(
        &self,
        request: &Request,
        shared: &Shared,
    ) -> Result<(PlanInput, Vec<Message>), CommandError> {
        let (mut input, notes, _) = self.plan_input(request, shared)?;
        // It is the one of today already, or the one that somebody gave the plan.
        input.number.clone_from(&request.number);
        request.keep_only(&mut input);
        Ok((input, notes))
    }

    /// The plans that `sheet.plans` is to draw, without drawing them.
    fn wanted_plans(&self, args: &Args) -> Result<WantedPlans, CommandError> {
        let (_, german) = self.plan_language(args);
        let by = need(args.choice("by"), "by")?;
        let only = self.in_storey(args)?;
        let doc = self.history.state();
        let mut items: Vec<Item> = Vec::new();
        let mut said = None;
        match by {
            "assembly" => {
                let names = self.element_names();
                let mut elements: Vec<&BuiltElement> = self.pieces().map(|(_, own)| own).collect();
                elements.sort_by(|a, b| in_order(a, b));
                for element in elements {
                    let key = &element.key;
                    let number = doc.element_numbers.get(key).unwrap_or_default();
                    items.push((
                        element_plan(key),
                        names.get(key).unwrap_or(&element.name).clone(),
                        number.to_string(),
                        Scope::Element(key.clone()),
                    ));
                }
                let of_elements = doc.elements_by_assembly();
                let owned: BTreeSet<u64> = doc
                    .assemblies
                    .iter()
                    .filter(|a| !a.is_plain())
                    .flat_map(|a| a.children.iter().copied())
                    .collect();
                for a in doc
                    .assemblies
                    .iter()
                    .filter(|a| !a.is_plain() && !owned.contains(&a.id))
                    .filter(|a| !of_elements.contains_key(&a.id))
                {
                    let letter = if german { "B" } else { "A" };
                    let number = a.label();
                    let number = number.unwrap_or_else(|| self.no_element(letter, a.id));
                    let name = plan_name(&a.name, german, true);
                    items.push((
                        format!("assembly {}", a.id),
                        name,
                        number,
                        Scope::Assembly(a.id),
                    ));
                }
            }
            "construction" => {
                for c in doc.constructions.iter() {
                    let name = plan_name(&c.name, german, false);
                    items.push((
                        format!("construction {}", c.id),
                        name,
                        self.numbers_on(
                            &Scope::Construction(c.id),
                            if german { "K" } else { "C" },
                            c.id,
                        ),
                        Scope::Construction(c.id),
                    ));
                }
            }
            "storey" => {
                for (at, (name, _)) in (0u64..).zip(storeys(doc)) {
                    items.push((
                        format!("storey {name}"),
                        name.clone(),
                        self.numbers_on(&Scope::Storey(name.clone()), "S", at + 1),
                        Scope::Storey(name),
                    ));
                }
                if !items.is_empty() && only.is_none() {
                    let own = self.plans_without_storey(german);
                    said = own.1;
                    items.extend(own.0);
                }
            }
            _ => {
                let mut groups: Vec<&str> = doc
                    .model
                    .elements()
                    .map(|(_, e)| e.attributes.group.trim())
                    .filter(|g| !g.is_empty())
                    .collect();
                // Wall 2 comes before wall 10.
                groups.sort_by(|a, b| natural_cmp(a, b).then(a.cmp(b)));
                groups.dedup();
                for (at, group) in (1..).zip(groups) {
                    let scope = Scope::Group(group.to_owned());
                    items.push((
                        format!("group {group}"),
                        group.to_owned(),
                        self.numbers_on(&scope, "G", at),
                        scope,
                    ));
                }
            }
        }
        if items.is_empty() {
            return Err(refused(
                "There is nothing to draw a plan for: no such elements, assemblies, groups, storeys or walls.",
                "Es gibt nichts, wofür ein Plan gezeichnet werden könnte: keine solchen Elemente, Baugruppen, Gruppen, Geschosse oder Wände.",
            ));
        }
        items.retain(|(_, _, _, scope)| {
            let parts = self.plan_scope(scope);
            let is_in = |storey: &BTreeSet<ElementId>| !parts.is_disjoint(storey);
            !parts.is_empty() && only.as_ref().is_none_or(is_in)
        });
        let chosen = args.elements("elements").unwrap_or_default();
        let chosen: BTreeSet<ElementId> = chosen.iter().copied().collect();
        if !chosen.is_empty() && !items.is_empty() {
            let all = items.len();
            items.retain(|(_, _, _, scope)| !self.plan_scope(scope).is_disjoint(&chosen));
            let (en, de) = match by {
                "assembly" => ("elements and assemblies", "Elementen und Baugruppen"),
                "construction" => ("constructions", "Konstruktionen"),
                "storey" => ("storeys", "Geschossen"),
                _ => ("groups", "Gruppen"),
            };
            if items.is_empty() {
                return Err(refused(
                    format!(
                        "There is no such plan for what is chosen. Choose nothing, and all {all} are drawn."
                    ),
                    format!(
                        "Für das Gewählte gibt es keinen solchen Plan. Ohne Auswahl werden alle {all} gezeichnet."
                    ),
                ));
            }
            // Plans of what is in no storey are not those of what is chosen.
            said = Some(Message::new(
                format!("Only for what is chosen: {} of {all} {en}.", items.len()),
                format!("Nur für das Gewählte: {} von {all} {de}.", items.len()),
            ));
        }
        let more = items
            .iter()
            .skip(MOST_AT_ONCE)
            .map(|(_, name, _, _)| name.clone())
            .collect();
        items.truncate(MOST_AT_ONCE);
        let views = views_of(args);
        let hidden = args.flag("hidden") == Some(true);
        let bores = args.flag("bores") == Some(true);
        let layers = layers_of(args);
        let requests: Vec<(String, Request)> = items
            .into_iter()
            .map(|(key, name, number, scope)| {
                (
                    key,
                    Request {
                        name,
                        number,
                        scope,
                        views: views.clone(),
                        look: None,
                        section: None,
                        only: None,
                        hidden,
                        bores,
                        fasteners: Fasteners::default(),
                        sheathing: None,
                        layers,
                        german,
                        ground: None,
                        permit: None,
                        load: None,
                        stands: None,
                        live: false,
                    },
                )
            })
            .collect();
        let requests = self.with_layer_plans(requests, layers, german);
        if requests.is_empty() {
            return Err(refused(
                "None of them holds a production part.",
                "Keines davon enthält ein Teil.",
            ));
        }
        Ok(WantedPlans {
            requests,
            said,
            more,
        })
    }

    /// What somebody at the window is asked before `sheet.plans` draws very many. None if there is nothing to ask, also
    /// where the command will be refused.
    pub(crate) fn question_about_plans(&mut self, params: &Value) -> Option<Message> {
        let (args, _) = self.read_args("sheet.plans", params).ok()?;
        let count = self.wanted_plans(&args).ok()?.requests.len();
        (count > MANY).then(|| {
            Message::new(
                format!("That will be {count} plans. If you choose parts first, only their plans are drawn."),
                format!("Das werden {count} Pläne. Wählst du vorher Teile, werden nur deren Pläne gezeichnet."),
            )
        })
    }

    /// The elements that `sheet.plans` leaves out because they go. The other plans show them with what is around them.
    fn plans_to_go(&self, args: &Args) -> Result<Option<Message>, CommandError> {
        if args.choice("by") != Some("assembly") {
            return Ok(None);
        }
        let storey = self.in_storey(args)?;
        let chosen = args.elements("elements").unwrap_or_default();
        let mut going = self.history.state().elements_to_go();
        going.retain(|(_, parts)| {
            (chosen.is_empty() || chosen.iter().any(|id| parts.contains(id)))
                && storey.as_ref().is_none_or(|own| !own.is_disjoint(parts))
        });
        let names = going.into_iter().map(|(name, _)| name);
        Ok(without_plan(names.collect()))
    }

    fn sheet_plans(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let format = Format::of(&path)?;
        let (language, _) = self.plan_language(args);
        let print = Print::of(args, language);
        let to_go = self.plans_to_go(args)?;
        let wanted = self.wanted_plans(args).map_err(|error| match error {
            CommandError::Refused(mut why) => {
                if let Some(to_go) = &to_go {
                    why.en.push_str(&format!(" {}", to_go.en));
                    why.de.push_str(&format!(" {}", to_go.de));
                }
                CommandError::Refused(why)
            }
            error => error,
        });
        let WantedPlans {
            requests,
            said,
            more,
        } = wanted?;
        let count = requests.len();
        let mut outcome = self.print_plans(requests, &path, format, print)?;
        // First of all, because somebody may have forgotten that something is chosen.
        outcome.notes.splice(0..0, said);
        if args.choice("by") == Some("assembly") {
            let mut scope = self.in_storey(args)?;
            if let Some(chosen) = args.elements("elements").filter(|ids| !ids.is_empty()) {
                scope = Some(
                    chosen
                        .iter()
                        .copied()
                        .filter(|id| scope.as_ref().is_none_or(|ids| ids.contains(id)))
                        .collect(),
                );
            }
            outcome
                .notes
                .extend(self.roofs_without_plans(scope.as_ref()));
            outcome
                .notes
                .extend(self.outside_assemblies(scope.as_ref()));
        }
        outcome.notes.extend(to_go);
        if count > MANY {
            let note = Message::new(
                format!("{count} plans. If you choose parts first, only their plans are drawn."),
                format!(
                    "{count} Pläne. Wählst du vorher Teile, werden nur deren Pläne gezeichnet."
                ),
            );
            outcome.notes.insert(0, note);
        }
        let omitted = more;
        let more = omitted.len();
        crate::exports::missing_plans(&mut outcome, omitted);
        if more > 0 {
            outcome.notes.push(Message::new(
                format!(
                    "{more} more {} left out: one run draws {MOST_AT_ONCE} plans at most.",
                    plural(more, "was", "were")
                ),
                format!(
                    "{more} {} {}: ein Aufruf zeichnet höchstens {MOST_AT_ONCE} Pläne.",
                    plural(more, "weiterer", "weitere"),
                    plural(more, "fehlt", "fehlen")
                ),
            ));
        }
        Ok(outcome)
    }
}

/// Whether a part of a house gives places to the dimensions of the plan of the whole: the loose
/// timbers, such as rafters and purlins, the plates and what frames an opening. Not the studs and
/// noggings of a wall, nor the sheets of a layer.
fn gives_dimensions(key: Option<&str>) -> bool {
    let Some(key) = key else { return true };
    let mut steps = key.split('/');
    let (first, second) = (steps.next(), steps.next());
    let numbered = |step: Option<&str>, letter: char| {
        step.and_then(|step| step.strip_prefix(letter))
            .is_some_and(|rest| rest.parse::<u32>().is_ok())
    };
    if numbered(first, 'f') {
        let is_layer = numbered(second, 'a') || numbered(second, 'u');
        let last = key.rsplit('/').next().unwrap_or_default();
        return !(is_layer || last.starts_with("block-"));
    }
    if !(numbered(first, 'w') && numbered(second, 'l')) {
        return true;
    }
    let last = key.rsplit('/').next().unwrap_or_default();
    ["bottom-plate", "top-plate", "jack-", "lintel", "sill"]
        .iter()
        .any(|kind| last.starts_with(kind))
}

fn layers_of(args: &Args) -> Layers {
    match args.choice("layers") {
        Some("layers") => Layers::Cladding,
        Some("outside") => Layers::Outside,
        Some("inside") => Layers::Inside,
        Some("all") => Layers::All,
        _ => Layers::Framing,
    }
}

fn views_of(args: &Args) -> Vec<String> {
    match args.choices("views") {
        Some(list) if !list.is_empty() => list.iter().map(|v| (*v).to_owned()).collect(),
        _ => vec!["auto".to_owned()],
    }
}
