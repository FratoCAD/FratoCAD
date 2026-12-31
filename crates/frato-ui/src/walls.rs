//! The constructions of the session, read from their values: walls, roofs, floors, and others.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{ConstructionView, Language, Text};
use frato_geom::{DVec2, DVec3};
use serde::Deserialize;
use serde_json::Value;

use crate::{format, texts};

/// What heat and vapour do in the layers of a construction.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Heat {
    /// None if something is missing for it; `said` names it.
    pub u_value: Option<f64>,
    said: Said,
    layers: Vec<HeatLayer>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Said {
    en: String,
    de: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
struct HeatLayer {
    thickness: f64,
    what: Said,
    resistance: Option<f64>,
    /// Moist and dry.
    sd_m: Option<[f64; 2]>,
}

impl Said {
    fn get(&self, language: Language) -> &str {
        match language {
            Language::English => &self.en,
            Language::German => &self.de,
        }
    }
}

impl Heat {
    /// The U-value with as many decimals as say something.
    pub fn u_text(&self, language: Language) -> String {
        let decimals = |u: f64| if u < 0.0995 { 3 } else { 2 };
        let u = self.u_value;
        u.map_or_else(String::new, |u| format::fixed(u, decimals(u), language))
    }

    /// The result in one line, or what is missing for it.
    pub fn said(&self, language: Language) -> &str {
        self.said.get(language)
    }

    /// What it was worked out from, a line for each layer from the inside to the outside.
    pub fn layers(&self, language: Language) -> String {
        let fixed = |value: f64, decimals| format::fixed(value, decimals, language);
        let lines = self.layers.iter().map(|layer| {
            let thickness = format::decimal(layer.thickness, 1, language);
            let mut line = format!("{thickness} mm {}", layer.what.get(language));
            if let Some(resistance) = layer.resistance {
                line += &format!(", R {}", fixed(resistance, 2));
            }
            if let Some([moist, dry]) = layer.sd_m {
                line += &format!(", sd {}", fixed(moist, 2));
                if dry - moist > 0.005 {
                    line += &format!("–{}", fixed(dry, 2));
                }
                line += " m";
            }
            line
        });
        let lines = lines.chain([texts::PLANNING_ONLY.get(language).to_owned()]);
        lines.collect::<Vec<_>>().join("\n")
    }
}

/// A layer of sheets in a build-up.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct SheetLayer {
    /// Its place, as `sheathing.fasten` takes it.
    pub layer: String,
    name: Said,
    /// What holds it, if that was said.
    pub fixing: Option<Fixing>,
}

impl SheetLayer {
    pub fn name(&self, language: Language) -> &str {
        self.name.get(language)
    }
}

/// The rule for the fasteners of a layer.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Fixing {
    /// A choice of `sheathing.fasten`.
    pub kind: String,
    pub diameter: f64,
    pub length: f64,
    pub crown: Option<f64>,
    pub edge: f64,
    pub field: f64,
    pub distance: Option<f64>,
    pub rows: u64,
    pub site: Option<SiteFixing>,
}

/// What differs for what is driven on the site.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct SiteFixing {
    pub spacing: f64,
    pub fastener: Option<Fastener>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Fastener {
    /// A choice of `sheathing.fasten`.
    pub kind: String,
    pub diameter: f64,
    pub length: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Wall {
    pub id: u64,
    pub name: String,
    /// The line of the wall in plan.
    pub start: [f64; 2],
    pub end: [f64; 2],
    /// The height of its foot.
    pub base: f64,
    pub height: f64,
    /// With a shaped head the nominal height is not the height as built.
    pub line: Vec<[f64; 2]>,
    /// A separate gable leaves the level plate at the given height.
    pub gable_apart: bool,
    /// It stands directly on another wall.
    on_wall: bool,
    storey_lap: StoreyLap,
    /// Its layers in one line, as `wall.edit` takes them.
    pub build_up: String,
    pub sheet_layers: Vec<SheetLayer>,
    pub heat: Heat,
    /// The group of construction details it is built with.
    pub group: Option<GroupMark>,
    pub start_detail: Option<ChosenDetail>,
    pub end_detail: Option<ChosenDetail>,
    pub joint_detail: Option<ChosenDetail>,
    details: Rules,
    /// What it is taken apart into, from its start.
    pub apart: Vec<Piece>,
    /// As in [`Piece`], if it is one element itself.
    pub element_number: Option<u64>,
    elements: Option<Vec<u64>>,
    #[serde(skip)]
    pub openings: Vec<Opening>,
}

/// How its inner sheets lap over the joint with the wall below.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct StoreyLap {
    pub lap: f64,
    on_upper: bool,
}

impl StoreyLap {
    /// As `storey_lap_on` of `wall.frame` has it.
    pub fn on(self) -> &'static str {
        if self.on_upper { "upper" } else { "lower" }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Opening {
    pub id: u64,
    wall: u64,
    /// `window` or `door`.
    pub kind: String,
    /// From the start of the wall to the near edge.
    pub position: f64,
    pub width: f64,
    pub height: f64,
    pub sill: f64,
    /// Chosen for this place; without it the usual one of the wall.
    pub detail: Option<ChosenDetail>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct GroupMark {
    pub id: String,
    pub name: String,
    pub state: u32,
    /// What was changed at the wall itself since, and with `kept/` before it what is left of an earlier group.
    changed: Vec<String>,
}

impl GroupMark {
    pub fn is_changed(&self) -> bool {
        self.changed.iter().any(|own| !own.starts_with("kept/"))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct ChosenDetail {
    pub name: String,
    details: Rules,
}

/// The rules of a wall or of a detail, as far as the window shows them.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Rules {
    joint: Option<Joints>,
    screws: BTreeMap<String, Screw>,
}

/// A screw between elements; without a length it follows from the timbers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Screw {
    diameter: f64,
    length: Option<f64>,
}

/// How large the elements of a wall may be; zero for any size.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Joints {
    pub longest: f64,
    /// In kilograms.
    pub heaviest: f64,
}

/// An element of a wall, a floor or a roof, which is built and put up by itself.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Piece {
    pub name: String,
    pub number: u64,
    /// That in the element list and on the sheet.
    pub element_number: Option<u64>,
    /// From the start of the wall, from the first edge of the floor across the joists, or from the left end of the
    /// side of the roof.
    pub from: f64,
    pub to: f64,
    /// Where one of a floor begins and ends along the joists, or one of a roof up the slope.
    along: Option<[f64; 2]>,
    /// The number of the side of a roof, and which part of its slope.
    pub side: Option<u64>,
    pub part: u64,
    /// In kilograms. None if it is not certain, in a drawing of an older version.
    pub weight: Option<f64>,
    /// There is no weight because the density of something in it is not known.
    pub no_density: bool,
    /// The number of the joint at its start if somebody put it there.
    pub joint: Option<u64>,
    pub elements: Vec<u64>,
}

impl Piece {
    /// What it weighs, or why nobody knows, and how large one of a floor or a roof is.
    pub fn summary(&self, language: Language) -> String {
        let weight = match self.weight {
            Some(weight) => texts::weighs(weight, language),
            None if self.no_density => texts::NO_DENSITY.get(language).to_owned(),
            None => texts::UNSURE_WEIGHT.get(language).to_owned(),
        };
        let Some([from, to]) = self.along else {
            return weight;
        };
        let measure = |value: f64| format::decimal(value, 1, language);
        let size = (measure(self.to - self.from), measure(to - from));
        format!("{weight}, {} × {} mm", size.0, size.1)
    }
}

impl Wall {
    pub fn elements(&self) -> &[u64] {
        self.elements.as_deref().unwrap_or_default()
    }

    /// Where it can do something, or is set although it does nothing.
    pub fn storey_lap(&self) -> Option<StoreyLap> {
        (self.on_wall || self.storey_lap.lap > 0.0).then_some(self.storey_lap)
    }

    /// How large its elements may be if it is taken apart where it is larger.
    pub fn joints(&self) -> Option<Joints> {
        let own = self.joint_detail.as_ref();
        own.and_then(|own| own.details.joint).or(self.details.joint)
    }

    /// The screws of its rule for a situation, as `wall.screws` takes them.
    pub fn screws(&self, situation: &str) -> Option<String> {
        let own = self.details.screws.get(situation)?;
        Some(match own.length {
            Some(length) => format!("{}x{length}", own.diameter),
            None => own.diameter.to_string(),
        })
    }

    pub fn length(&self) -> f64 {
        let [x, y] = self.way();
        x.hypot(y)
    }

    fn way(&self) -> [f64; 2] {
        [self.end[0] - self.start[0], self.end[1] - self.start[1]]
    }

    /// The middle of an opening on the line of the wall.
    pub fn middle_of(&self, opening: &Opening) -> [f64; 3] {
        let along = (opening.position + opening.width / 2.0) / self.length().max(1.0);
        let [x, y] = self.way();
        [
            self.start[0] + x * along,
            self.start[1] + y * along,
            self.base + opening.sill + opening.height / 2.0,
        ]
    }
}

/// All walls with their openings, by number. What cannot be read is left out.
pub(crate) fn read(constructions: &[ConstructionView]) -> Vec<Wall> {
    let mut walls = Vec::new();
    for view in constructions.iter().filter(|view| view.kind == "walls") {
        let openings: Vec<Opening> = entries(&view.params, "openings");
        let own: Vec<Wall> = entries(&view.params, "walls");
        walls.extend(own.into_iter().map(|wall| {
            let openings = openings.iter().filter(|opening| opening.wall == wall.id);
            let mut openings: Vec<Opening> = openings.cloned().collect();
            openings.sort_by(|a, b| a.position.total_cmp(&b.position));
            Wall { openings, ..wall }
        }));
    }
    walls.sort_by_key(|wall| wall.id);
    walls
}

fn entries<T: for<'de> Deserialize<'de>>(params: &Value, name: &str) -> Vec<T> {
    let list = params.get(name).and_then(Value::as_array);
    let list = list.into_iter().flatten();
    list.filter_map(|entry| T::deserialize(entry).ok())
        .collect()
}

/// A roof among the constructions.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Roof {
    pub rules: Value,
    pub number: u64,
    pub name: String,
    pub sides: Vec<Side>,
    pub openings: Vec<RoofOpening>,
    pub dormers: Vec<Dormer>,
    /// The main roofs it ends at.
    pub joins: Vec<Join>,
    pub area_m2: f64,
    /// Only if its outline is one.
    pub rectangle: Option<Rectangle>,
    pub sheet_layers: Vec<SheetLayer>,
    /// Only if it has layers.
    pub heat: Option<Heat>,
    /// What it is taken apart into, side by side.
    pub apart: Vec<Piece>,
    division: RoofDivision,
    /// In millimetres, by the kind of line.
    lengths: BTreeMap<String, f64>,
    /// The number the session has for it, and the timbers that belong to it.
    #[serde(skip)]
    pub construction: u64,
    #[serde(skip)]
    pub elements: Vec<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Side {
    pub gable: bool,
    /// Radians.
    pitch: f64,
    /// Over the eaves, and over the gable for a side that is one.
    overhang: f64,
    verge: f64,
}

/// A window or a chimney in a roof.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct RoofOpening {
    pub id: u64,
    /// `window` or `chimney`.
    pub kind: String,
    pub middle: [f64; 2],
    /// The height of the middle.
    pub height: f64,
    /// Along the eaves, and up the slope.
    pub width: f64,
    pub length: f64,
    /// Timbers stay away from it by this much.
    pub clear: f64,
    /// From the left end of its side, seen from outside, and from the eaves up the slope.
    pub position: f64,
    pub up: f64,
}

/// A dormer of a roof.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Dormer {
    pub id: u64,
    /// What roof it has: `shed`, `gable` or `hip`.
    pub kind: String,
    /// The middle of its front, seen from above, and the height of the roof there.
    pub place: [f64; 2],
    pub foot: f64,
    pub width: f64,
    /// Over the front, from the roof to its own.
    pub height: f64,
    /// Radians.
    pub pitch: f64,
    pub overhang: f64,
    /// Over the cheeks; a shed has none.
    pub side_overhang: Option<f64>,
    /// From the front to where it meets the roof.
    pub depth: f64,
    /// As for an opening.
    pub position: f64,
    pub up: f64,
    pub build_up: String,
}

/// Where a roof ends at a main roof.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Join {
    /// The number of the main roof.
    pub roof: u64,
    pub board: Board,
    /// False as long as they do not reach each other.
    pub meets: bool,
}

/// A valley board; without a width it is as wide as needed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Board {
    pub thickness: f64,
    pub width: Option<f64>,
}

/// The lines of a roof that are measured, in the order in which one speaks of them.
const LINES: [(&str, Text); 7] = [
    ("ridge", Text::new("Ridge", "First")),
    ("top_edge", Text::new("Top edge", "Pultfirst")),
    ("hip", Text::new("Hips", "Grate")),
    (
        "ridge_hip",
        Text::new("Hips between ridges", "Verfallgrate"),
    ),
    ("valley", Text::new("Valleys", "Kehlen")),
    ("verge", Text::new("Verges", "Ortgänge")),
    ("eaves", Text::new("Eaves", "Traufen")),
];

impl Roof {
    /// What all sides with a surface have in common; `None` if they differ.
    pub fn pitch(&self) -> Option<f64> {
        self.common(false, |side| side.pitch)
    }

    pub fn overhang(&self) -> Option<f64> {
        self.common(false, |side| side.overhang)
    }

    /// Over the gables, if there are any.
    pub fn verge(&self) -> Option<f64> {
        self.common(true, |side| side.verge)
    }

    fn common(&self, gable: bool, read: fn(&Side) -> f64) -> Option<f64> {
        let mut own = self.sides.iter().filter(|side| side.gable == gable);
        let first = read(own.next()?);
        own.all(|side| (read(side) - first).abs() < 1e-6)
            .then_some(first)
    }

    /// How large its elements may be if it is taken apart where it is larger.
    pub fn limits(&self) -> Option<Limits> {
        self.division.rules?.limits
    }

    /// The group of construction details that it is taken apart by.
    pub fn group(&self) -> Option<&GroupMark> {
        self.division.group.as_ref()
    }

    /// The detail that was chosen in it for the joints.
    pub fn detail(&self) -> Option<&str> {
        self.division.detail.as_deref()
    }

    /// Whether an element begins at a joint, by its place in the list; otherwise it is the first of its slope.
    pub fn is_behind_joint(&self, place: usize) -> bool {
        let slope = |piece: &Piece| (piece.side, piece.part);
        let own = self.apart.get(place).map(slope);
        let mut before = self.apart.iter().take(place);
        before.any(|piece| Some(slope(piece)) == own)
    }

    /// The lengths that are not zero, in metres.
    fn lengths(&self, language: Language) -> impl Iterator<Item = (&'static str, String)> {
        LINES.into_iter().filter_map(move |(key, name)| {
            let length = self.lengths.get(key).filter(|length| **length > 0.5)?;
            let length = format::fixed(length / 1000.0, 2, language);
            Some((name.get(language), format!("{length} m")))
        })
    }

    /// What the roofer wants to know first.
    pub fn facts(&self, language: Language) -> Vec<(&'static str, String)> {
        let pitch = self.pitch().map_or_else(
            || texts::DIFFERENT.get(language).to_owned(),
            |pitch| format!("{}°", format::decimal(pitch.to_degrees(), 2, language)),
        );
        let area = format!("{} m²", format::fixed(self.area_m2, 2, language));
        let first = [
            (texts::PITCH.get(language), pitch),
            (texts::AREA.get(language), area),
        ];
        first.into_iter().chain(self.lengths(language)).collect()
    }

    /// The same in one line.
    pub fn summary(&self, language: Language) -> String {
        let facts = self.facts(language).into_iter();
        let facts = facts.map(|(label, value)| format!("{label} {value}"));
        facts.collect::<Vec<_>>().join(", ")
    }
}

/// All roofs, by number.
pub(crate) fn roofs(constructions: &[ConstructionView]) -> Vec<Roof> {
    let views = constructions.iter().filter(|view| view.kind == "roof");
    let roofs = views.filter_map(|view| {
        Some(Roof {
            construction: view.id,
            elements: view.elements.clone(),
            ..Roof::deserialize(&view.params).ok()?
        })
    });
    let mut roofs: Vec<Roof> = roofs.collect();
    roofs.sort_by_key(|roof| roof.number);
    roofs
}

/// A joist floor among the constructions.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Floor {
    pub trimmer_joint: Option<String>,
    pub joint: String,
    pub number: u64,
    pub name: String,
    pub area_m2: f64,
    /// Only if its outline is one.
    pub rectangle: Option<Rectangle>,
    /// The upper side of its layers.
    pub top: f64,
    pub level: Level,
    /// The layers on the joists in one line, as `floor.frame` takes them.
    pub layers_above: String,
    /// The same for what is between them.
    pub layers_between: String,
    pub sheet_layers: Vec<SheetLayer>,
    pub heat: Heat,
    pub openings: Vec<FloorOpening>,
    pub girders: Vec<FloorGirder>,
    /// What it is taken apart into, row by row.
    pub apart: Vec<Piece>,
    /// As in [`Piece`], if it is one element itself.
    pub element_number: Option<u64>,
    division: Division,
    rules: Joists,
    #[serde(skip)]
    pub elements: Vec<u64>,
}

/// The outline of a roof or a floor.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub(crate) struct Rectangle {
    pub length: f64,
    pub width: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Division {
    limits: Option<Limits>,
}

/// How a roof is taken apart.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
struct RoofDivision {
    rules: Option<Division>,
    /// The group of construction details that they came from.
    group: Option<GroupMark>,
    /// The detail in it; without it the usual one.
    detail: Option<String>,
}

/// How large the elements of a floor or a roof may be; zero for any size.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Limits {
    pub widest: f64,
    pub longest: f64,
    /// In kilograms.
    pub heaviest: f64,
}

/// The height of the joists, by what it was given.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Level {
    /// Their underside.
    Bottom(f64),
    /// Their upper side.
    Top(f64),
}

impl Default for Level {
    fn default() -> Self {
        Self::Bottom(0.0)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct FloorOpening {
    pub id: u64,
    /// `stairs`, `chimney` or `other`.
    pub kind: String,
    pub middle: [f64; 2],
    /// Along the joists or square to them, and across that.
    pub length: f64,
    pub width: f64,
    /// Timbers and sheets stay away from it by this much.
    pub clear: f64,
}

/// A beam under the joists of a floor or between them.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct FloorGirder {
    pub beam: Beam,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Beam {
    pub id: u64,
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub section: Section,
    /// `under` or `flush`.
    pub place: String,
    pub posts: Option<Posts>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Posts {
    pub spacing: f64,
}

impl Beam {
    pub fn length(&self) -> f64 {
        let [(x0, y0), (x1, y1)] = [self.from, self.to].map(|[x, y]| (x, y));
        (x1 - x0).hypot(y1 - y0)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Joists {
    joist: Section,
    spacing: Spacing,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct Section {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Spacing {
    Grid { distance: f64 },
    Even { largest: f64 },
}

impl Default for Spacing {
    fn default() -> Self {
        Self::Grid { distance: 0.0 }
    }
}

impl Floor {
    pub fn joist(&self) -> Section {
        self.rules.joist
    }

    /// How large its elements may be if it is taken apart where it is larger.
    pub fn limits(&self) -> Option<Limits> {
        self.division.limits
    }

    /// From middle to middle; the largest if they are spread evenly.
    pub fn spacing(&self) -> f64 {
        let (Spacing::Grid { distance: wide } | Spacing::Even { largest: wide }) =
            self.rules.spacing;
        wide
    }

    /// What one wants to know of it, in one line.
    pub fn summary(&self, language: Language) -> String {
        let area = texts::AREA.get(language);
        let area = format!("{area} {} m²", format::fixed(self.area_m2, 2, language));
        let measure = |value: f64| format::decimal(value, 1, language);
        let section = self.joist();
        let joists = texts::joists(
            &format!("{} × {}", measure(section.width), measure(section.height)),
            &measure(self.spacing()),
            language,
        );
        let layers = (!self.layers_above.is_empty()).then(|| self.layers_above.clone());
        let all = [area, joists].into_iter().chain(layers);
        all.collect::<Vec<_>>().join(", ")
    }
}

/// All floors, by number.
pub(crate) fn floors(constructions: &[ConstructionView]) -> Vec<Floor> {
    let views = constructions.iter().filter(|view| view.kind == "floor");
    let floors = views.filter_map(|view| {
        Some(Floor {
            elements: view.elements.clone(),
            ..Floor::deserialize(&view.params).ok()?
        })
    });
    let mut floors: Vec<Floor> = floors.collect();
    floors.sort_by_key(|floor| floor.number);
    floors
}

/// A construction of which the window knows no more than what the session says, such as a stair.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Other {
    pub kind: &'static str,
    pub number: u64,
    pub name: String,
    pub params: Value,
    pub elements: Vec<u64>,
}

impl Other {
    /// The value of this name, either its own or one of those it keeps together: the width of a stair
    /// stands among its rules.
    pub fn value(&self, name: &str) -> Option<&Value> {
        let inside = || {
            self.params
                .as_object()?
                .values()
                .find_map(|own| own.get(name))
        };
        self.params.get(name).or_else(inside)
    }

    pub fn measure(&self, name: &str) -> Option<f64> {
        self.params.get(name)?.as_f64()
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct TimberOpening {
    pub number: u64,
    pub side: u64,
    pub position: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub sill: f64,
}

#[derive(Debug, Deserialize)]
pub(crate) struct OpeningTarget {
    pub number: u64,
    pub side: u64,
    origin: [f64; 3],
    along: [f64; 2],
    width: f64,
    height: f64,
    depth: f64,
    timbers: Vec<u64>,
}

impl OpeningTarget {
    pub fn bounds_timber(&self, id: u64) -> bool {
        self.timbers.contains(&id)
    }

    pub fn middle(&self) -> DVec3 {
        let along = DVec2::from_array(self.along);
        let plan = along * (self.width / 2.0) + along.perp() * (self.depth / 2.0);
        DVec3::from_array(self.origin) + plan.extend(self.height / 2.0)
    }

    /// Distance to the clear box for a jamb or rail; otherwise the distance along the
    /// viewing ray to the nearer face of the opening. The axes come from the laid wall.
    pub fn hit(
        &self,
        origin: DVec3,
        direction: DVec3,
        [mut from, mut to]: [f64; 2],
        timber: Option<(u64, DVec3)>,
    ) -> Option<(bool, f64)> {
        let start = DVec3::from_array(self.origin);
        let along = DVec2::from_array(self.along);
        let across = along.perp().extend(0.0);
        let along = along.extend(0.0);
        let hit = timber.map(|(id, point)| (id, point, (point - origin).dot(direction)));
        if let Some((_, point, _)) = hit
            .filter(|(id, _, t)| self.bounds_timber(*id) && (from - 1e-6..=to + 1e-6).contains(t))
        {
            let at = point - start;
            let x = at.dot(along);
            let z = at.z;
            let gap = (-x)
                .max(x - self.width)
                .max(0.0)
                .hypot((-z).max(z - self.height).max(0.0));
            return Some((true, gap));
        }
        if let Some((_, _, t)) = hit {
            to = to.min(t + 1e-6);
        }
        // Intersect the clipped visible ray with the clear opening, including its depth
        // when a section runs through the wall rather than in front of it.
        let at = origin - start;
        for (axis, extent) in [
            (along, self.width),
            (across, self.depth),
            (DVec3::Z, self.height),
        ] {
            let place = at.dot(axis);
            let slope = direction.dot(axis);
            if slope.abs() < 1e-9 {
                if !(-1e-6..=extent + 1e-6).contains(&place) {
                    return None;
                }
                continue;
            }
            let first = -place / slope;
            let last = (extent - place) / slope;
            from = from.max(first.min(last));
            to = to.min(first.max(last));
        }
        (from <= to).then_some((false, from))
    }
}

/// The parts of elements of older versions of which it is not certain what is in them.
pub(crate) fn unsure(constructions: &[ConstructionView]) -> BTreeSet<u64> {
    let all = constructions.iter();
    let all = all.filter_map(|view| view.params.get("unsure")?.as_array());
    all.flatten().filter_map(Value::as_u64).collect()
}

/// The constructions of all kinds that are not read above, by kind and number.
pub(crate) fn others(constructions: &[ConstructionView]) -> Vec<Other> {
    let others = constructions.iter();
    let others = others.filter(|view| !["walls", "roof", "floor"].contains(&view.kind));
    let others = others.map(|view| Other {
        kind: view.kind,
        number: view
            .params
            .get("number")
            .and_then(Value::as_u64)
            .unwrap_or(view.id),
        name: view.name.clone(),
        params: view.params.clone(),
        elements: view.elements.clone(),
    });
    let mut others: Vec<Other> = others.collect();
    others.sort_by_key(|other| (other.kind, other.number));
    others
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Nobody knows what an element of an older drawing weighs if it is not certain what is in it. Its wall, floor or roof
    /// is there all the same, and in place of the weight it says why.
    #[test]
    fn elements_without_a_certain_weight_are_there() {
        let view = |kind, params| ConstructionView {
            id: 1,
            name: String::new(),
            kind,
            params,
            elements: Vec::new(),
        };
        let apart = json!([
            {"from": 0.0, "to": 2500.0, "along": [0.0, 4000.0], "weight": null},
            {"from": 2500.0, "to": 5000.0, "weight": 120.0},
            {"from": 5000.0, "to": 6000.0, "weight": null, "no_density": true},
        ]);
        let all = [
            view(
                "walls",
                json!({"walls": [{"id": 1, "apart": apart}], "unsure": [4, 5]}),
            ),
            view("floor", json!({"number": 1, "apart": apart})),
            view("roof", json!({"number": 1, "apart": apart})),
        ];
        let (walls, floors, roofs) = (read(&all), floors(&all), roofs(&all));
        for apart in [&walls[0].apart, &floors[0].apart, &roofs[0].apart] {
            let said = apart.iter().map(|own| own.summary(Language::German));
            let expected = [
                "Gewicht nicht sicher, aus älterer Version, 2500 × 4000 mm",
                "etwa 120 kg",
                "Gewicht nicht bekannt, eine Rohdichte fehlt",
            ];
            assert_eq!(said.collect::<Vec<_>>(), expected);
        }
        // Their parts say it in the properties.
        assert_eq!(unsure(&all), BTreeSet::from([4, 5]));
    }
}
