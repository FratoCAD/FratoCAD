//! `list.envelope`: the parts around the heated rooms with their areas, directions, U-values, masses and heat capacities,
//! for energy advice. Specification: `docs/specs/building-envelope.md`, stage 1.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use frato_command::{
    Cell, Column, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, Table, Text, number, plural,
};
use frato_geom::{Areas, DVec2, DVec3};
use frato_lists::{ListTable, list_to_csv, to_xlsx_book};
use frato_roof::OpeningKind as InRoof;
use frato_wall::{OpeningKind, Wall};
use serde_json::{Value, json};

use crate::borders::{Border, Borders, ColdSide, Part, Piece, Uncovered, borders};
use crate::commands::{list_error, write_file};
use crate::doc::Doc;
use crate::floor_plan::FloorPlan;
use crate::floors::floors_of;
use crate::list_print::is_pdf;
use crate::lists::{LANGUAGE, is_excel};
use crate::modules::Module;
use crate::params::Args;
use crate::recipe::{Plans, Recipe};
use crate::roof_plan::RoofPlan;
use crate::roofs::roofs_of;
use crate::room_names::{no_rooms, square_metres};
use crate::rooms::{Measured, Room, Rooms, area_tolerance};
use crate::session::Session;
use crate::specs::{p, spec, t};
use crate::storey_names::{IN_STOREY, is_same};
use crate::u_value::{
    DormerPart, Towards, Unit, WallKey, Wanted, as_built, dormers_as_built, of_dormer, of_floor,
    of_roof, of_wall, what,
};
use crate::walls::plans_of;
use crate::window_fields::places_of;
use crate::window_plan::Spot;
use crate::windows::windows_of;

pub(crate) static MODULE: Module = Module {
    specs: &[LIST],
    run: |session, id, args| match id {
        "list.envelope" => session.list_envelope(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

const LIST: CommandSpec = spec(
    "list.envelope",
    t("envelopelist", "hüllliste"),
    t("List for energy advice", "Liste für die Energieberatung"),
    t(
        "Lists the walls, floors, roofs, windows and doors around the heated rooms: area with and without openings, direction, what lies on the other side, U-value, mass and heat capacity, and writes it as a CSV, Excel or PDF file if you want. Unless you set it otherwise, named rooms count as heated, or all rooms if none is named. It is a help for planning and no proof.",
        "Listet die Wände, Decken, Dächer, Fenster und Türen um die beheizten Räume: Fläche mit und ohne Öffnungen, Himmelsrichtung, was auf der anderen Seite liegt, U-Wert, Masse und Speicherfähigkeit, und schreibt das auf Wunsch als CSV-, Excel- oder PDF-Datei. Wenn nicht anders eingestellt, zählen Räume mit Namen als beheizt. Hat keiner einen Namen, gilt das für alle. Das hilft beim Planen und ist kein Nachweis.",
    ),
    CommandGroup::List,
    None,
    &[
        p("path", "File", "Datei", ParamKind::Path, Fallback::Optional),
        IN_STOREY,
        LANGUAGE,
    ],
);

const PROOF: Text = t(
    "Planning aid, no proof. U-values as in ISO 6946, for walls with all their timber, for roofs and floors with its usual spacing. Heat capacity inside: 10 cm rule.",
    "Planungshilfe, kein Nachweis. U-Werte nach ISO 6946, bei Wänden mit allem Holz, bei Dächern und Decken mit dem üblichen Abstand der Hölzer. Wirksame Speicherfähigkeit: 10-cm-Regel.",
);
pub(crate) const AS_DRAWN: Text = t(
    "Areas as drawn, outside of each part. Strips at the edges of floors are missing; the sum is not the area of the envelope.",
    "Flächen wie gezeichnet, Außenmaß je Bauteil. Streifen an Deckenrändern fehlen, die Summe ist nicht die Hüllfläche.",
);
const NOT_SET: Text = t("not set", "nicht gesetzt");
/// So many parts or rooms are named in a note.
const MOST_SAID: usize = 12;
/// Flatter than this a part has no direction, in degrees.
const LEVEL: f64 = 0.5;

fn nothing() -> Message {
    Message::new("", "")
}

/// The first of them in one line, and how many more there are.
fn joined(all: &[Message]) -> Message {
    let mut en: Vec<String> = Vec::new();
    let mut de: Vec<String> = Vec::new();
    for own in all.iter().take(MOST_SAID) {
        en.push(own.en.clone());
        de.push(own.de.clone());
    }
    let more = all.len().saturating_sub(MOST_SAID);
    if more > 0 {
        en.push(format!("{more} more"));
        de.push(format!("{more} weitere"));
    }
    Message::new(en.join(", "), de.join(", "))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Wall,
    Opening,
    Floor,
    Roof,
    Body,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::Wall => "wall",
            Self::Opening => "opening",
            Self::Floor => "floor",
            Self::Roof => "roof",
            Self::Body => "body",
        }
    }

    fn word(self) -> Text {
        match self {
            Self::Wall => t("Wall", "Wand"),
            Self::Opening => t("Opening", "Öffnung"),
            Self::Floor => t("Floor", "Decke"),
            Self::Roof => t("Roof", "Dach"),
            Self::Body => t("Body", "Körper"),
        }
    }
}

impl Border {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Neighbour => "neighbour",
            Self::Ground => "ground",
            Self::Heated => "heated",
            Self::Unheated => "unheated",
            Self::Outside => "outside",
        }
    }

    pub(crate) fn word(self) -> Text {
        match self {
            Self::Neighbour => t("heated neighbour", "beheizter Nachbar"),
            Self::Ground => t("ground", "Erdreich"),
            Self::Heated => t("heated room", "beheizter Raum"),
            Self::Unheated => t("unheated room", "unbeheizter Raum"),
            Self::Outside => t("outside", "Außenluft"),
        }
    }

    fn towards(self) -> Towards {
        match self {
            Self::Outside => Towards::Outside,
            Self::Ground => Towards::Ground,
            Self::Neighbour | Self::Heated | Self::Unheated => Towards::Room,
        }
    }
}

const POINTS: [Text; 8] = [
    t("N", "N"),
    t("NE", "NO"),
    t("E", "O"),
    t("SE", "SO"),
    t("S", "S"),
    t("SW", "SW"),
    t("W", "W"),
    t("NW", "NW"),
];

/// Which way a part faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Facing {
    /// Whole degrees clockwise from north.
    Toward(u16),
    /// It faces some way, and nobody said where north is.
    Unsaid,
    None,
}

impl Facing {
    fn of(kind: Kind, normal: Option<DVec3>, north: Option<f64>) -> Self {
        let Some(normal) = normal.filter(|own| {
            if kind == Kind::Floor {
                pitch_of(*own) >= 5.0
            } else {
                pitch_of(*own) > LEVEL
            }
        }) else {
            return Self::None;
        };
        let Some(north) = north else {
            return Self::Unsaid;
        };
        let turn = normal.x.atan2(normal.y).to_degrees() - north;
        Self::Toward(turn.rem_euclid(360.0).round() as u16 % 360)
    }

    fn degrees(self) -> Option<u16> {
        match self {
            Self::Toward(degrees) => Some(degrees),
            Self::Unsaid | Self::None => None,
        }
    }

    fn point(self) -> Option<usize> {
        // Each reaches 22.5° to both sides.
        self.degrees()
            .map(|own| usize::from((own * 2 + 45) / 90) % POINTS.len())
    }

    fn compass(self) -> Option<Text> {
        POINTS.get(self.point()?).copied()
    }

    fn cell(self, language: Language) -> Cell {
        match (self, self.compass()) {
            (_, Some(point)) => Cell::Text(point.get(language).to_owned()),
            (Self::Unsaid, _) => Cell::Text(NOT_SET.get(language).to_owned()),
            _ => Cell::Empty,
        }
    }
}

/// From level to upright, in degrees.
fn pitch_of(normal: DVec3) -> f64 {
    normal.z.abs().clamp(0.0, 1.0).acos().to_degrees()
}

/// A value that somebody typed or that was worked out.
#[derive(Debug, Clone, Copy, Default)]
struct Known {
    typed: Option<f64>,
    reckoned: Option<f64>,
}

impl Known {
    fn value(self) -> Option<f64> {
        self.typed.or(self.reckoned)
    }
}

/// A row of the list.
pub(crate) struct Row {
    /// `wall 1`; the same for every part of it.
    pub part: Message,
    pub source: Part,
    pub kind: Kind,
    pub name: String,
    storey: Message,
    construction: Message,
    pub border: Border,
    ground_typed: bool,
    pub cold_side: ColdSide,
    pub is_door: bool,
    pub is_ceiling: bool,
    facing: Facing,
    pitch: Option<f64>,
    gross: f64,
    net: f64,
    u: Known,
    mass: Known,
    whole: Option<f64>,
    inside: Option<f64>,
    /// For each of the two heated rooms on its sides.
    sides: Option<[f64; 2]>,
    /// Why there is no U-value.
    lacks: Option<Message>,
}

/// A missing boundary is not a part with an unknown U-value: there is no row for it.
pub(crate) struct BoundaryGap {
    room: usize,
    above: bool,
    area: f64,
    at: DVec2,
    opening: bool,
    overlap: Option<u32>,
    pub holds_back: bool,
}

/// The search for the widest point stops within 5 mm. A long narrow joint
/// may be thinner than that: in that case step just inside one of its edges.
fn gap_point(area: &Areas) -> Option<DVec2> {
    let piece = area.pieces().max_by(|a, b| a.area().total_cmp(&b.area()))?;
    if let Some((at, _)) = piece.middle() {
        return Some(at);
    }
    let rings = piece.rings();
    for ring in &rings {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let normal = (*b - *a).normalize_or_zero().perp();
            for step in [0.5, -0.5, 0.05, -0.05] {
                let at = a.midpoint(*b) + normal * step;
                if piece.contains(at) {
                    return Some(at);
                }
            }
        }
    }
    rings.first()?.first().copied()
}

impl BoundaryGap {
    fn of(gap: Uncovered, rooms: &Rooms, measured: &[Measured]) -> Option<Self> {
        let area = gap.area.area();
        let volume = &measured.get(gap.room)?.volume;
        let free = gap.overlap.map_or(area, |(_, free)| free);
        let holds_back = !gap.opening && volume.too_much_missing(free);
        // Never withhold totals without saying why, even in a very small room.
        let limit = 0.05e6;
        if !gap.opening
            && (!holds_back || gap.overlap.is_some())
            && area < limit - area_tolerance(limit)
        {
            return None;
        }
        Some(Self {
            room: rooms.rooms.get(gap.room)?.number,
            above: gap.above,
            area: square_metres(area),
            at: gap_point(&gap.area)?,
            opening: gap.opening,
            overlap: gap.overlap.map(|(floor, _)| floor),
            holds_back,
        })
    }

    pub fn value(&self) -> Value {
        let note = self.note();
        json!({
            "room": self.room,
            "side": if self.above { "above" } else { "below" },
            "area_m2": rounded(self.area, 2),
            "at": self.at.to_array().map(|x| rounded(x, 1)),
            "opening": self.opening, "holds_back": self.holds_back,
            "en": note.en, "de": note.de,
        })
    }

    pub fn note(&self) -> Message {
        let room = self.room;
        let place = format!(" (X {:.0}, Y {:.0} mm)", self.at.x, self.at.y);
        if let Some(floor) = self.overlap {
            let (en, de) = if self.above {
                ("above", "über")
            } else {
                ("below", "unter")
            };
            return Message::new(
                format!(
                    "Floor {floor} {en} heated room {room}: {} m² overlap counted once{place}.",
                    number(self.area, 2, Language::English)
                ),
                format!(
                    "Decke {floor} {de} beheiztem Raum {room}: {} m² Überlappung nur einmal gezählt{place}.",
                    number(self.area, 2, Language::German)
                ),
            );
        }
        let (en, de) = match (self.above, self.opening) {
            (true, false) => (
                "Ceiling or roof missing above",
                "Decke oder Dach fehlt über",
            ),
            (false, false) => ("Floor missing below", "Boden fehlt unter"),
            (true, true) => ("Ceiling opening above", "Deckenöffnung über"),
            (false, true) => ("Floor opening below", "Bodenöffnung unter"),
        };
        let (extra, extra_de) = if self.opening {
            (
                " This area is not included in the sum.",
                " Diese Fläche ist nicht in der Summe enthalten.",
            )
        } else {
            ("", "")
        };
        let area = |language| number(self.area, 2, language);
        Message::new(
            format!(
                "{en} heated room {room}: {} m²{place}.{extra}",
                area(Language::English)
            ),
            format!(
                "{de} beheiztem Raum {room}: {} m²{place}.{extra_de}",
                area(Language::German)
            ),
        )
    }
}

pub(crate) struct Envelope {
    pub gaps: Vec<BoundaryGap>,
    pub cold_frames: Vec<MissingFrame>,
    floor_areas: Vec<f64>,
    pub rows: Vec<Row>,
    heating: Vec<(bool, bool)>,
    pub notes: Vec<Message>,
    unused_ground: BTreeSet<u32>,
    pub house: Vec<Message>,
    omits_timberwalls: bool,
    pub extra: Vec<Message>,
    pub heated_attic: bool,
}

pub(crate) struct MissingFrame {
    pub part: Message,
    pub elements: Vec<u64>,
    storey: String,
}

/// What a part is, before it is known what lies beside it.
struct Named<'a> {
    part: Message,
    kind: Kind,
    name: String,
    /// Empty if nobody named it.
    storey: &'a str,
    u: Option<f64>,
    mass: Option<f64>,
}

/// What stands in the drawing, by its numbers.
struct Drawn<'a> {
    doc: &'a Doc,
    plans: &'a Plans,
    walls: HashMap<u32, (&'a Wall, String)>,
    openings: HashMap<u32, &'a frato_wall::Opening>,
    roofs: HashMap<u32, &'a RoofPlan>,
    floors: HashMap<u32, &'a FloorPlan>,
    shares: HashMap<WallKey, f64>,
    language: Language,
}

/// How a value that is written with so many decimals reads as a number.
fn rounded(value: f64, decimals: u8) -> f64 {
    let steps = 10_f64.powi(decimals.into());
    (value * steps).round() / steps
}

pub(crate) fn cell(value: Option<f64>, decimals: u8) -> Cell {
    value.map_or(Cell::Empty, |value| Cell::Number { value, decimals })
}

/// The layers from the warm side, with what is left out of the U-value.
fn construction(unit: &Unit, reverse: bool) -> Message {
    let of = |language: Language| {
        let layers = unit.courses.iter().map(|own| {
            let (thickness, what) = (own.stratum.thickness, what(&own.stratum, language));
            let decimals = usize::from((thickness - thickness.round()).abs() > 0.05);
            format!("{} {what}", number(thickness, decimals, language))
        });
        let mut layers = layers.collect::<Vec<_>>();
        if reverse {
            layers.reverse();
        }
        let mut out = layers.join("; ");
        if unit.is_ventilated {
            out += t(
                " (U-value up to the ventilated air gap)",
                " (U-Wert bis zur Hinterlüftung)",
            )
            .get(language);
        }
        if unit.is_open {
            let without = unit.open_timbers().get(language);
            out += &format!(" ({}{without})", t("U-value", "U-Wert").get(language));
        }
        out
    };
    Message::new(of(Language::English), of(Language::German))
}

impl<'a> Drawn<'a> {
    fn of(doc: &'a Doc, plans: &'a Plans, language: Language) -> Self {
        let walls = plans_of(plans).flat_map(|(_, plan)| {
            let own = plan.set.walls.iter();
            own.map(move |wall| (wall.id.0, (wall, plan.wall_name(wall.id.0, language))))
        });
        let openings = plans_of(plans).flat_map(|(_, plan)| &plan.set.openings);
        let mut shares = as_built(doc, None);
        shares.extend(dormers_as_built(plans, None));
        Self {
            doc,
            plans,
            walls: walls.collect(),
            openings: openings.map(|own| (own.id.0, own)).collect(),
            roofs: roofs_of(plans).map(|own| (own.number, own)).collect(),
            floors: floors_of(plans).map(|own| (own.number, own)).collect(),
            shares,
            language,
        }
    }

    /// The order of the windows must never decide the U-value of an opening.
    fn whole_window(&self, wall: &Wall, opening: &frato_wall::Opening) -> Option<f64> {
        let id = opening.id.0;
        let mut windows = windows_of(self.plans).filter(|own| own.opening == Some(id));
        let window = windows.next()?;
        let uw = window.order.uw?;
        if windows.next().is_some() || window.field != 0 || places_of(self.plans, id)?.is_shared {
            return None;
        }
        let fills = (window.host.width - opening.width).abs() < 1e-6
            && (window.host.height - opening.height).abs() < 1e-6
            && window.spot.is_like(&Spot::of(wall, opening));
        fills.then_some(uw)
    }

    fn named(&self, part: Part) -> Option<Named<'a>> {
        let language = self.language;
        let blank = |part: Message, kind: Kind, name: String, storey: &'a str| Named {
            part,
            kind,
            name,
            storey,
            u: None,
            mass: None,
        };
        let of_roof = |number: u32, en: String, de: String, kind: Kind| {
            let roof = self.roofs.get(&number)?;
            let part = Message::new(
                format!("roof {number} {en}"),
                format!("Dach {number}, {de}"),
            );
            let name = format!(
                "{}, {}",
                roof.title(language),
                match language {
                    Language::English => en,
                    Language::German => de,
                }
            );
            Some(blank(part, kind, name, &roof.storey))
        };
        match part {
            Part::Wall(number) => {
                let (wall, name) = self.walls.get(&number)?;
                let part = Message::new(format!("wall {number}"), format!("Wand {number}"));
                Some(Named {
                    u: wall.u_value,
                    mass: wall.mass,
                    ..blank(part, Kind::Wall, name.clone(), &wall.storey)
                })
            }
            Part::Opening(number) => {
                let opening = self.openings.get(&number)?;
                let (wall, wall_name) = self.walls.get(&opening.wall.0)?;
                let word = match opening.kind {
                    OpeningKind::Door => t("Door", "Tür"),
                    OpeningKind::Window => t("Window", "Fenster"),
                };
                let name = format!("{} {number}, {wall_name}", word.get(language));
                let part = Message::new(format!("opening {number}"), format!("Öffnung {number}"));
                Some(Named {
                    u: opening.u_value.or_else(|| self.whole_window(wall, opening)),
                    ..blank(part, Kind::Opening, name, &wall.storey)
                })
            }
            Part::Floor(number) => {
                let floor = self.floors.get(&number)?;
                let part = Message::new(format!("floor {number}"), format!("Decke {number}"));
                Some(Named {
                    u: floor.u_value,
                    mass: floor.mass,
                    ..blank(part, Kind::Floor, floor.title(language), &floor.storey)
                })
            }
            Part::Ceiling(number) => {
                of_roof(number, "ceiling".into(), "Kehldecke".into(), Kind::Floor)
            }
            Part::Roof(number, side) => {
                let roof = self.roofs.get(&number)?;
                let (en, de) = (format!("side {side}"), format!("Seite {side}"));
                Some(Named {
                    u: roof.u_value,
                    mass: roof.mass,
                    ..of_roof(number, en, de, Kind::Roof)?
                })
            }
            Part::RoofWindow(number, id) => {
                let roof = self.roofs.get(&number)?;
                let mut openings = roof.openings.iter();
                let own = openings.find(|own| own.id == id && own.kind == InRoof::Window)?;
                let (en, de) = (format!("window {id}"), format!("Fenster {id}"));
                Some(Named {
                    u: own.u_value,
                    ..of_roof(number, en, de, Kind::Opening)?
                })
            }
            Part::Dormer(number, id, own) => {
                let word = own.word();
                let en = format!("dormer {id} {}", word.en);
                let de = format!("Gaube {id} {}", word.de);
                let kind = match own {
                    DormerPart::Roof => Kind::Roof,
                    DormerPart::Cheeks | DormerPart::Front => Kind::Wall,
                };
                of_roof(number, en, de, kind)
            }
            Part::DormerWindow(number, id) => {
                let (en, de) = (format!("dormer {id} window"), format!("Gaube {id} Fenster"));
                of_roof(number, en, de, Kind::Opening)
            }
            Part::Body(id) => {
                let element = self.doc.model.element(id)?;
                let part = Message::new(format!("body {id}"), format!("Körper {id}"));
                Some(Named {
                    u: element.u_value,
                    mass: element.mass,
                    ..blank(
                        part,
                        Kind::Body,
                        element.attributes.name.clone(),
                        &element.attributes.storey,
                    )
                })
            }
        }
    }

    /// The layers of a part towards what lies there.
    fn unit(&self, piece: &Piece) -> Option<Unit> {
        let wanted = Wanted {
            towards: Some(piece.border.towards()),
            is_down: piece.normal.is_some_and(|own| own.z < 0.0),
            ..Wanted::default()
        };
        match piece.part {
            Part::Wall(number) => {
                let (wall, name) = self.walls.get(&number)?;
                Some(of_wall(wall, name.clone(), &wanted))
            }
            Part::Floor(number) => Some(of_floor(self.floors.get(&number)?, &wanted)),
            Part::Ceiling(number) => crate::u_value::of_ceiling(self.roofs.get(&number)?),
            Part::Roof(number, _) => of_roof(self.roofs.get(&number)?, &wanted),
            Part::Dormer(number, id, own) => {
                let roof = self.roofs.get(&number)?;
                let dormers = roof.built_dormers();
                let dormer = dormers.iter().find(|dormer| dormer.plan.id == id)?;
                let mut units = of_dormer(roof, dormer, &wanted).into_iter();
                units.find(|unit| unit.dormer.is_some_and(|(_, part)| part == own))
            }
            Part::Opening(_) | Part::RoofWindow(..) | Part::DormerWindow(..) | Part::Body(_) => {
                None
            }
        }
    }
}

/// Whether each room counts as heated, and whether somebody said so.
fn heating(doc: &Doc, rooms: &Rooms) -> Vec<(bool, bool)> {
    let has_name = rooms.rooms.iter().any(|room| !room.name.is_empty());
    let of = |room: &Room| {
        let given = room.given.and_then(|at| doc.rooms.get(at)?.heated);
        let preset = !has_name || !room.name.is_empty();
        (given.unwrap_or(preset), given.is_some())
    };
    rooms.rooms.iter().map(of).collect()
}

/// What one kind of part adds up to.
#[derive(Default)]
struct Sum {
    net: f64,
    /// Mass, whole heat capacity and that inside: none if no part has a value, and how many have none.
    stored: [(Option<f64>, usize); 3],
}

impl Sum {
    fn add(&mut self, row: &Row) {
        let area = square_metres(row.net);
        self.net += area;
        if row.kind == Kind::Opening {
            return;
        }
        let values = [row.mass.value(), row.whole, row.inside];
        for ((sum, lacks), value) in self.stored.iter_mut().zip(values) {
            match value {
                Some(value) => *sum = Some(sum.unwrap_or(0.0) + value * area),
                None => *lacks += 1,
            }
        }
    }

    fn cells(&self) -> [Cell; 3] {
        self.stored.map(|(sum, _)| cell(sum, 0))
    }

    fn values(&self) -> [Option<f64>; 3] {
        self.stored.map(|(sum, _)| sum.map(|own| rounded(own, 0)))
    }
}

type Heading = (Kind, Border, Option<usize>, bool);

pub(crate) const fn column(
    key: &'static str,
    en: &'static str,
    de: &'static str,
    unit: &'static str,
) -> Column {
    Column {
        key,
        label: t(en, de),
        unit,
    }
}

const COLUMNS: [Column; 18] = [
    column("part", "Part", "Bauteil", ""),
    column("kind", "Kind", "Art", ""),
    column("name", "Name", "Name", ""),
    column("storey", "Storey", "Geschoss", ""),
    column(
        "construction",
        "Build-up from the warm side",
        "Aufbau von der warmen Seite",
        "",
    ),
    column("borders", "Borders on", "Grenzt an", ""),
    column("azimuth", "Direction", "Richtung", "°"),
    column("compass", "Compass", "Himmelsrichtung", ""),
    column("pitch", "Pitch", "Neigung", "°"),
    column("gross", "Gross", "Brutto", "m²"),
    column("net", "Net", "Netto", "m²"),
    column("u_value", "U-value", "U-Wert", "W/(m²K)"),
    column("u_from", "U-value is", "U-Wert ist", ""),
    column(
        "u_reckoned",
        "U from the layers",
        "U aus den Schichten",
        "W/(m²K)",
    ),
    column("mass", "Mass", "Masse", "kg/m²"),
    column("mass_from", "Mass is", "Masse ist", ""),
    column(
        "heat_capacity",
        "Heat capacity, whole",
        "Speicherfähigkeit gesamt",
        "Wh/(m²K)",
    ),
    column(
        "heat_capacity_inside",
        "Heat capacity inside, 10 cm rule",
        "Speicherfähigkeit wirksam, 10-cm-Regel",
        "Wh/(m²K)",
    ),
];

const SUMS: [Column; 7] = [
    column("kind", "Kind", "Art", ""),
    column("borders", "Borders on", "Grenzt an", ""),
    column("compass", "Compass", "Himmelsrichtung", ""),
    column("net", "Net", "Netto", "m²"),
    column("mass", "Mass", "Masse", "kg"),
    column(
        "heat_capacity",
        "Heat capacity, whole",
        "Speicherfähigkeit gesamt",
        "Wh/K",
    ),
    column(
        "heat_capacity_inside",
        "Heat capacity inside, 10 cm rule",
        "Speicherfähigkeit wirksam, 10-cm-Regel",
        "Wh/K",
    ),
];

const ROOMS: [Column; 6] = [
    column("room", "Room", "Raum", ""),
    column("name", "Name", "Name", ""),
    column("storey", "Storey", "Geschoss", ""),
    column("area", "Area", "Fläche", "m²"),
    column("heated", "Heated", "Beheizt", ""),
    column("why", "Because", "Grund", ""),
];

/// `typed` or `reckoned`; nothing without a value.
fn origin(known: Known, language: Language) -> Cell {
    let word = match known {
        Known { typed: Some(_), .. } => t("typed", "eingetragen"),
        Known {
            reckoned: Some(_), ..
        } => t("worked out", "gerechnet"),
        _ => return Cell::Empty,
    };
    Cell::Text(word.get(language).to_owned())
}

impl Row {
    pub fn energy_inputs(&self) -> (f64, Option<f64>) {
        (square_metres(self.net), self.u.value())
    }

    fn cells(&self, language: Language) -> Vec<Cell> {
        let text = |text: &str| match text {
            "" => Cell::Empty,
            text => Cell::Text(text.to_owned()),
        };
        vec![
            text(self.part.get(language)),
            text(self.kind.word().get(language)),
            text(&self.name),
            text(self.storey.get(language)),
            text(self.construction.get(language)),
            text(if self.ground_typed {
                t("ground (typed)", "Erdreich (eingetragen)").get(language)
            } else {
                self.border.word().get(language)
            }),
            self.facing
                .degrees()
                .map_or(Cell::Empty, |own| Cell::Integer(own.into())),
            self.facing.cell(language),
            cell(self.pitch, 0),
            cell(Some(square_metres(self.gross)), 2),
            cell(Some(square_metres(self.net)), 2),
            cell(self.u.value(), 3),
            origin(self.u, language),
            cell(self.u.reckoned, 3),
            cell(self.mass.value(), 1),
            origin(self.mass, language),
            cell(self.whole, 1),
            cell(self.inside, 1),
        ]
    }

    fn value(&self) -> Value {
        let short = |value: Option<f64>, decimals: u8| value.map(|own| rounded(own, decimals));
        let area = |area: f64| rounded(square_metres(area), 2);
        let mut value = json!({
            "part": self.part.en,
            "kind": self.kind.key(),
            "name": self.name,
            "storey": self.storey.en,
            "construction": self.construction.en,
            "borders": self.border.key(),
            "azimuth": self.facing.degrees(),
            "compass": self.facing.compass().map(|own| own.en),
            "pitch": short(self.pitch, 0),
            "gross_m2": area(self.gross),
            "net_m2": area(self.net),
            "u_value": short(self.u.value(), 3),
            "u_typed": self.u.typed.is_some(),
            "u_reckoned": short(self.u.reckoned, 3),
            "mass_kg_m2": short(self.mass.value(), 1),
            "mass_typed": self.mass.typed.is_some(),
            "heat_capacity": short(self.whole, 1),
            "heat_capacity_inside": short(self.inside, 1),
        });
        if self.ground_typed
            && let Some(fields) = value.as_object_mut()
        {
            fields.insert("neighbour_typed".to_owned(), json!(true));
        }
        if let (Some(value), Some(sides)) = (value.as_object_mut(), self.sides) {
            let sides = sides.map(|own| rounded(own, 1));
            value.insert("heat_capacity_sides".to_owned(), json!(sides));
        }
        value
    }

    fn heading(&self) -> Heading {
        let is_unsaid = self.facing == Facing::Unsaid;
        (self.kind, self.border, self.facing.point(), is_unsaid)
    }
}

impl Session {
    fn envelope_row(&self, drawn: &Drawn<'_>, piece: &Piece, rooms: &Rooms) -> Option<Row> {
        let Named {
            part,
            kind,
            name,
            storey,
            u,
            mass,
        } = drawn.named(piece.part)?;
        let unit = drawn.unit(piece);
        let materials = &self.materials;
        let share = unit
            .as_ref()
            .and_then(|unit| unit.built_share(&drawn.shares));
        let worked_out = unit.as_ref().map(|unit| unit.worked_out(share, materials));
        let stored = unit.as_ref().map(|unit| unit.stored(share, materials));
        let is_shared = piece.border == Border::Heated;
        let inside = |is_from_behind: bool| {
            let unit = unit.as_ref()?;
            unit.stored_inside(share, materials, is_from_behind, is_shared)
        };
        let sides = is_shared
            .then(|| Some([inside(false)?, inside(true)?]))
            .flatten();
        // A floor already has its courses in the direction of heat flow.
        let reverse = piece.is_from_behind && kind == Kind::Wall;
        let inside = if is_shared {
            sides.map(|[one, other]| one + other)
        } else {
            inside(reverse)
        };
        let reckoned = worked_out.as_ref().and_then(|own| own.u_value());
        let lacks = match (&worked_out, kind) {
            _ if u.or(reckoned).is_some() => None,
            (Some(own), _) => own.why_none(),
            (None, Kind::Roof)
                if let Part::Roof(n, _) = piece.part
                    && !drawn.roofs.get(&n)?.timbers =>
            {
                Some(crate::u_value::inactive_layers(n))
            }
            (None, Kind::Roof) => Some(Message::new("no layers", "keine Schichten")),
            (None, _) => Some(Message::new("not typed", "nicht eingetragen")),
        };
        let of_room = || {
            let room = rooms.rooms.get(piece.room)?;
            Some(rooms.storeys.get(room.storey)?.name.clone())
        };
        let own = Message::new(storey, storey);
        let upright = matches!(kind, Kind::Wall | Kind::Opening).then_some(90.0);
        let level = (kind == Kind::Floor).then_some(0.0);
        Some(Row {
            part,
            source: piece.part,
            kind,
            name,
            storey: if storey.is_empty() {
                of_room().unwrap_or(own)
            } else {
                own
            },
            construction: unit
                .as_ref()
                .map_or_else(nothing, |unit| construction(unit, reverse)),
            border: piece.border,
            ground_typed: piece.border == Border::Ground
                && matches!(piece.part,
                Part::Floor(number) if drawn.floors.get(&number)?.neighbour.is_some()),
            cold_side: piece.cold_side,
            is_door: matches!(piece.part, Part::Opening(number)
                if drawn.openings.get(&number).is_some_and(|opening| opening.kind == OpeningKind::Door)),
            is_ceiling: kind == Kind::Floor && !piece.is_from_behind,
            facing: Facing::of(kind, piece.normal, self.history.state().project.north),
            pitch: piece.normal.map(pitch_of).or(upright).or(level),
            gross: piece.gross,
            net: piece.net,
            u: Known { typed: u, reckoned },
            mass: Known {
                typed: mass,
                reckoned: stored.and_then(|own| own.mass),
            },
            whole: stored.and_then(|own| own.whole),
            inside,
            sides,
            lacks,
        })
    }

    pub(crate) fn envelope(
        &self,
        rooms: &Rooms,
        language: Language,
    ) -> Result<Envelope, CommandError> {
        if rooms.rooms.is_empty() {
            return Err(no_rooms(rooms));
        }
        let projected = self.history.state().after_change();
        let doc = projected.as_ref();
        let plans = doc.constructions.plans();
        let heating = heating(doc, rooms);
        let is_heated: Vec<bool> = heating.iter().map(|(own, _)| *own).collect();
        let measured = doc.measured(&rooms.rooms);
        let Borders {
            pieces,
            cold_frames,
            uncovered,
            left_out,
            partly,
            lofts: attics,
        } = borders(doc, &plans, rooms, &is_heated, &measured);
        let drawn = Drawn::of(doc, &plans, language);
        let rows: Vec<_> = pieces
            .iter()
            .filter_map(|piece| self.envelope_row(&drawn, piece, rooms))
            .collect();
        // A later edit can put a room under a floor. Keep the choice in the
        // drawing, but say when none of this floor uses it, even after a copy.
        let mut unused_ground: BTreeSet<_> = drawn
            .floors
            .values()
            .filter(|floor| floor.neighbour.is_some())
            .map(|floor| floor.number)
            .collect();
        for row in &rows {
            if row.ground_typed
                && let Part::Floor(number) = row.source
            {
                unused_ground.remove(&number);
            }
        }
        let notes = say_heated(rooms, &heating, &attics);
        let omitted = omitted_timberwalls(doc, !cold_frames.is_empty());
        let cold_frames = doc
            .constructions
            .iter()
            .filter_map(|own| {
                let Recipe::Timberwall(frame) = &own.recipe else {
                    return None;
                };
                let number = frame.number;
                cold_frames.contains(&number).then(|| MissingFrame {
                    part: Message::new(
                        format!("timber-framed wall {number}"),
                        format!("Fachwerkwand {number}"),
                    ),
                    elements: own.parts().map(|(_, id)| id.0).collect(),
                    storey: frame.storey.clone(),
                })
            })
            .collect();
        let omits_timberwalls = omitted.is_some();
        let mut house = say_house(&plans);
        house.extend(omitted);
        let gaps = uncovered
            .into_iter()
            .filter_map(|gap| BoundaryGap::of(gap, rooms, &measured))
            .collect();
        let floor_areas = measured
            .iter()
            .map(|own| square_metres(own.floor.area()))
            .collect();
        let extra = say_partly(&partly)
            .into_iter()
            .chain(say_left_out(&drawn, &left_out))
            .collect();
        let heated_attic = rooms
            .rooms
            .iter()
            .zip(&is_heated)
            .any(|(room, heated)| *heated && attics.contains(&room.number));
        Ok(Envelope {
            gaps,
            cold_frames,
            floor_areas,
            rows,
            heating,
            notes,
            unused_ground,
            house,
            omits_timberwalls,
            extra,
            heated_attic,
        })
    }

    fn list_envelope(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let rooms = self.rooms();
        let language = self.list_language(args);
        let Envelope {
            mut rows,
            cold_frames,
            mut gaps,
            floor_areas,
            heating,
            notes,
            mut unused_ground,
            house,
            omits_timberwalls,
            extra,
            ..
        } = self.envelope(&rooms, language)?;
        let only = args.text("storey").map(str::trim);
        let only = only.filter(|name| !name.is_empty());
        let is_meant = |storey: &Message| {
            only.is_none_or(|only| is_same(&storey.en, only) || is_same(&storey.de, only))
        };
        let storey_of = |room: &Room| {
            let storey = rooms.storeys.get(room.storey);
            storey.map_or_else(nothing, |own| own.name.clone())
        };
        let meant: Vec<_> = rooms
            .rooms
            .iter()
            .zip(&heating)
            .zip(floor_areas)
            .filter(|((room, _), _)| is_meant(&storey_of(room)))
            .collect();
        if only.is_some() {
            gaps.retain(|gap| {
                rooms
                    .room(gap.room)
                    .is_some_and(|room| is_meant(&storey_of(room)))
            });
        }
        rows.retain(|row| is_meant(&row.storey));
        if rows.is_empty() && meant.is_empty() {
            // Says which storeys there are if this is none.
            self.parts_of_storey(only)?;
        }

        let mut sums: BTreeMap<Heading, Sum> = BTreeMap::new();
        let mut whole = Sum::default();
        for row in &rows {
            sums.entry(row.heading()).or_default().add(row);
            whole.add(row);
        }

        let mut below = vec![Message::from(AS_DRAWN), Message::from(PROOF)];
        below.extend(notes);
        if rows.iter().any(|row| row.facing == Facing::Unsaid) {
            below.push(Message::new(
                "No directions: the project does not say where north is. `project` with `north` sets it.",
                "Keine Himmelsrichtungen: Im Projekt steht nicht, wo Norden ist. „projekt“ mit „norden“ trägt es ein.",
            ));
        }
        below.extend(air_below(&rows));
        if only.is_some() {
            let listed: BTreeSet<_> = rows
                .iter()
                .filter_map(|row| match row.source {
                    Part::Floor(number) => Some(number),
                    _ => None,
                })
                .collect();
            unused_ground.retain(|number| listed.contains(number));
        }
        if let Some(first) = unused_ground.first() {
            let ids = floor_numbers(&unused_ground);
            below.push(Message::new(
                format!("Ground was entered but is not used in this list for {} {ids}. To clear it: `envelope.set floor={first} neighbour=none`.", plural(unused_ground.len(), "floor", "floors")),
                format!("Der Eintrag Erdreich zählt in dieser Liste nicht für {} {ids}. Zum Entfernen: „hüllwerte decke={first} nachbar=nichts“.", plural(unused_ground.len(), "Decke", "Decken")),
            ));
        }
        below.extend(say_rows(&rows));
        below.extend(gaps.iter().map(BoundaryGap::note));
        below.extend(house);
        if only.is_none() {
            below.extend(extra);
        }

        if let Some(path) = args.text("path") {
            let parts = Table {
                columns: COLUMNS.to_vec(),
                rows: rows.iter().map(|row| row.cells(language)).collect(),
                totals: Vec::new(),
            };
            let mut parts = ListTable::from(&parts);
            parts.title = Message::new("Parts for energy advice", "Bauteile Energieberatung");
            parts.notes.clone_from(&below);
            let empty = || Cell::Empty;
            let lines = sums.iter().map(|(heading, sum)| {
                let (kind, border, point, is_unsaid) = *heading;
                let compass = point.and_then(|at| POINTS.get(at)).copied();
                let compass = compass.or(is_unsaid.then_some(NOT_SET));
                let [mass, capacity, inside] = sum.cells();
                vec![
                    Cell::Text(kind.word().get(language).to_owned()),
                    Cell::Text(border.word().get(language).to_owned()),
                    compass.map_or(Cell::Empty, |own| Cell::Text(own.get(language).to_owned())),
                    cell(Some(sum.net), 2),
                    mass,
                    capacity,
                    inside,
                ]
            });
            let [mass, capacity, inside] = whole.cells();
            let sums = Table {
                columns: SUMS.to_vec(),
                rows: lines.collect(),
                totals: vec![
                    Cell::Text("Σ".to_owned()),
                    empty(),
                    empty(),
                    empty(),
                    mass,
                    capacity,
                    inside,
                ],
            };
            let mut sums = ListTable::from(&sums);
            sums.title = Message::new("Sums", "Summen");
            sums.notes.extend(say_sums(&whole));
            let lines = meant.iter().map(|((room, own), area)| {
                let (is_heated, is_set) = **own;
                let word = |own: Text| Cell::Text(own.get(language).to_owned());
                vec![
                    Cell::Integer(i64::try_from(room.number).unwrap_or(i64::MAX)),
                    Cell::Text(room.name.clone()),
                    Cell::Text(storey_of(room).get(language).to_owned()),
                    cell(Some(*area), 2),
                    word(if is_heated {
                        t("yes", "ja")
                    } else {
                        t("no", "nein")
                    }),
                    word(if is_set {
                        t("set", "gesetzt")
                    } else {
                        t("preset", "Vorgabe")
                    }),
                ]
            });
            let lines = Table {
                columns: ROOMS.to_vec(),
                rows: lines.collect(),
                totals: Vec::new(),
            };
            let mut lines = ListTable::from(&lines);
            lines.title = Message::new("Rooms", "Räume");
            self.write_blocks(Path::new(path), [parts, sums, lines], language)?;
        }

        let missing = |is_missing: &dyn Fn(&Row) -> bool| {
            let mut names: Vec<&str> = Vec::new();
            for row in rows.iter().filter(|row| is_missing(row)) {
                if !names.contains(&row.part.en.as_str()) {
                    names.push(&row.part.en);
                }
            }
            names
        };
        let mut missing_u = missing(&|row| row.u.value().is_none());
        missing_u.extend(
            cold_frames
                .iter()
                .filter(|frame| only.is_none_or(|name| is_same(&frame.storey, name)))
                .map(|frame| frame.part.en.as_str()),
        );
        let has_mass = |row: &Row| row.kind != Kind::Opening;
        let of_rooms = meant.iter().map(|((room, own), area)| {
            json!({
                "room": room.number,
                "name": room.name,
                "storey": storey_of(room).en,
                "area": rounded(*area, 2),
                "heated": own.0,
                "why": if own.1 { "set" } else { "preset" },
            })
        });
        let of_sums = sums.iter().map(|(heading, sum)| {
            let (kind, border, point, _) = *heading;
            let [mass, capacity, inside] = sum.values();
            json!({
                "kind": kind.key(),
                "borders": border.key(),
                "compass": point.and_then(|at| POINTS.get(at)).map(|own| own.en),
                "net_m2": rounded(sum.net, 2),
                "mass_kg": mass,
                "heat_capacity_wh_k": capacity,
                "heat_capacity_inside_wh_k": inside,
            })
        });
        let [mass, capacity, inside] = whole.values();
        let value = json!({
            "measured": "as_drawn",
            "parts": rows.iter().map(Row::value).collect::<Vec<_>>(),
            "sums": of_sums.collect::<Vec<_>>(),
            "mass_kg": mass,
            "heat_capacity_wh_k": capacity,
            "heat_capacity_inside_wh_k": inside,
            "rooms": of_rooms.collect::<Vec<_>>(),
            "missing": {
                "boundaries": gaps.iter().map(BoundaryGap::value).collect::<Vec<_>>(),
                "u_value": missing_u,
                "mass": missing(&|row| has_mass(row) && row.mass.value().is_none()),
                "heat_capacity": missing(&|row| {
                    has_mass(row) && (row.whole.is_none() || row.inside.is_none())
                }),
            },
        });
        let mut notes = say_parts(&rows, !omits_timberwalls);
        notes.extend(say_sums(&whole));
        notes.extend(below);
        Ok(Outcome {
            value,
            notes,
            ..Outcome::default()
        })
    }

    /// Several tables in one file: sheets of a workbook, or one below the other.
    pub(crate) fn write_blocks<const N: usize>(
        &self,
        path: &Path,
        mut tables: [ListTable; N],
        language: Language,
    ) -> Result<(), CommandError> {
        let head = self.history.state().project.list_head();
        if let Some(first) = tables.first_mut() {
            first.head = head;
        }
        let bytes = if is_pdf(path) {
            self.list_pages(tables.iter(), language)?
        } else if is_excel(path) {
            let title = tables.first().map(|own| own.title.get(language));
            let sheets: Vec<(String, &ListTable)> = (tables.iter())
                .map(|own| (own.title.get(language).to_owned(), own))
                .collect();
            to_xlsx_book(title.unwrap_or_default(), &sheets, language).map_err(list_error)?
        } else {
            let mut csv = self.csv_in(language);
            let mut out = Vec::new();
            for (at, table) in tables.iter_mut().enumerate() {
                if at > 0 {
                    csv.bom = false;
                    out.extend_from_slice(if csv.crlf { b"\r\n" } else { b"\n" });
                    table.head.push(table.title.clone());
                }
                out.extend(list_to_csv(table, &csv).map_err(list_error)?);
            }
            out
        };
        write_file(path, &bytes)
    }
}

/// `wall 1: outside, S, 23.10 m², U 0.254`, one after the other.
fn say_parts(rows: &[Row], all_wall_kinds: bool) -> Vec<Message> {
    let line = |row: &Row, language: Language| {
        let mut out = format!("{}: ", row.part.get(language));
        out += row.border.word().get(language);
        if let Some(point) = row.facing.compass() {
            out += &format!(", {}", point.get(language));
        }
        out += &format!(", {} m²", number(square_metres(row.net), 2, language));
        match row.u.value() {
            Some(u) => out += &format!(", U {} W/(m²K)", number(u, 3, language)),
            None => out += t(", no U-value", ", kein U-Wert").get(language),
        }
        out
    };
    let shown = rows.iter().take(MOST_SAID);
    let mut out: Vec<Message> = shown
        .map(|row| Message::new(line(row, Language::English), line(row, Language::German)))
        .collect();
    let more = rows.len().saturating_sub(MOST_SAID);
    if more > 0 {
        out.push(Message::new(
            format!("And {more} more; they are in the list."),
            format!("Und {more} weitere; sie stehen in der Liste."),
        ));
    }
    if rows.is_empty() && all_wall_kinds {
        out.push(Message::new(
            "No wall, floor or roof borders on a heated room.",
            "Keine Wand, keine Decke und kein Dach grenzt an einen beheizten Raum.",
        ));
    }
    out
}

/// What all of it weighs and stores, and how many parts are missing in that.
fn say_sums(whole: &Sum) -> Vec<Message> {
    let labels = [
        (t("Mass", "Masse"), "kg"),
        (
            t("Heat capacity, whole", "Speicherfähigkeit gesamt"),
            "Wh/K",
        ),
        (
            t(
                "Heat capacity inside, 10 cm rule",
                "Speicherfähigkeit wirksam, 10-cm-Regel",
            ),
            "Wh/K",
        ),
    ];
    let line = |label: Text, unit: &str, (sum, lacks): (Option<f64>, usize), language| {
        let label = label.get(language);
        let mut out = match sum {
            Some(sum) => format!("{label}: {} {unit}", number(sum, 0, language)),
            None => format!("{label}: {}", t("unknown", "nicht bekannt").get(language)),
        };
        if lacks > 0 {
            out += &match language {
                Language::English => {
                    format!(", without {lacks} {}", plural(lacks, "part", "parts"))
                }
                Language::German => {
                    format!(", ohne {lacks} {}", plural(lacks, "Bauteil", "Bauteile"))
                }
            };
        }
        out + "."
    };
    let sums = labels.into_iter().zip(whole.stored);
    let sums = sums.map(|((label, unit), sum)| {
        Message::new(
            line(label, unit, sum, Language::English),
            line(label, unit, sum, Language::German),
        )
    });
    sums.collect()
}

/// Which rooms count as heated and why.
fn say_heated(rooms: &Rooms, heating: &[(bool, bool)], attics: &BTreeSet<usize>) -> Vec<Message> {
    let all = || rooms.rooms.iter().zip(heating);
    let title = |room: &Room| {
        let of = |language| match room.name.as_str() {
            "" => {
                let storey = rooms.storeys.get(room.storey);
                let storey = storey.map_or("", |own| own.name.get(language));
                format!("{} ({storey})", room.title(language))
            }
            name => name.to_owned(),
        };
        Message::new(of(Language::English), of(Language::German))
    };
    let mut out = Vec::new();
    let has_name = rooms.rooms.iter().any(|room| !room.name.is_empty());
    let is_preset = all().any(|(_, (_, is_set))| !is_set);
    if !has_name && is_preset {
        let attics = all().filter(|(room, (is_heated, is_set))| {
            *is_heated && !is_set && attics.contains(&room.number)
        });
        let attics: Vec<Message> = attics.map(|(room, _)| title(room)).collect();
        let (mut en, mut de) = (
            "No room has a name yet. Rooms without an explicit setting count as heated.".to_owned(),
            "Noch hat kein Raum einen Namen. Räume ohne eigene Vorgabe zählen als beheizt."
                .to_owned(),
        );
        if !attics.is_empty() {
            let Message { en: a, de: b, .. } = joined(&attics);
            en += &format!(" Among them the attic: {a}.");
            de += &format!(" Darunter das Dachgeschoss: {b}.");
        }
        en += " Once a room has a name, the preset heats only named rooms.";
        de += " Sobald ein Raum einen Namen hat, sind ohne eigene Vorgabe nur benannte Räume beheizt.";
        out.push(Message::new(en, de));
    }
    let cold = |is_set: bool| -> Vec<Message> {
        let own = all().filter(|(_, own)| **own == (false, is_set));
        own.map(|(room, _)| title(room)).collect()
    };
    let nameless = cold(false);
    if !nameless.is_empty() {
        let Message { en, de, .. } = joined(&nameless);
        out.push(Message::new(
            format!("Not heated, as they have no name while others have one: {en}. `envelopedata` with `heated` changes that."),
            format!("Nicht beheizt, weil sie keinen Namen haben und andere schon: {de}. „hüllwerte“ mit „beheizt“ ändert das."),
        ));
    }
    let said = cold(true);
    if !said.is_empty() {
        let Message { en, de, .. } = joined(&said);
        out.push(Message::new(
            format!("Set as not heated: {en}."),
            format!("Als unbeheizt gesetzt: {de}."),
        ));
    }
    out
}

fn floor_numbers(numbers: &BTreeSet<u32>) -> String {
    numbers
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Only a free underside above the ground limit can be outside air here.
/// A typed ground contact has already replaced that border. A ceiling faces up.
pub(crate) fn air_below(rows: &[Row]) -> Option<Message> {
    let floors: BTreeSet<_> = rows
        .iter()
        .filter_map(|row| match row.source {
            Part::Floor(number) if !row.is_ceiling && row.border == Border::Outside => Some(number),
            _ => None,
        })
        .collect();
    let first = floors.first()?;
    let ids = floor_numbers(&floors);
    let (en, de) = if floors.len() == 1 {
        (
            format!("Floor {ids} counts as over open air. If it lies on the ground:"),
            format!("Unter Decke {ids} wird Außenluft angenommen. Bei Erdreich:"),
        )
    } else {
        (
            format!("Floors {ids} count as over open air. For ground contact, for example:"),
            format!("Unter den Decken {ids} wird Außenluft angenommen. Bei Erdreich zum Beispiel:"),
        )
    };
    Some(Message::new(
        format!("{en} `envelope.set floor={first} neighbour=ground`."),
        format!("{de} „hüllwerte decke={first} nachbar=erdreich“."),
    ))
}

/// What the rows have or lack.
fn say_rows(rows: &[Row]) -> Vec<Message> {
    let mut out = Vec::new();
    let free: BTreeSet<_> = rows
        .iter()
        .filter_map(|row| match row.source {
            Part::Floor(number)
                if !row.is_ceiling && matches!(row.border, Border::Outside | Border::Ground) =>
            {
                Some(number)
            }
            _ => None,
        })
        .collect();
    if rows.iter().any(|row| {
        matches!(row.source, Part::Floor(number) if free.contains(&number))
            && (row.cold_side == ColdSide::Cellar || row.border == Border::Heated)
    }) {
        out.push(Message::new(
            "Where only part of a floor has rooms below it, the split follows clear room areas.",
            "Liegen nur unter einem Teil der Decke Räume, zählen für die Aufteilung die lichten Raumflächen.",
        ));
    }
    let typed = rows.iter();
    let typed =
        typed.map(|row| usize::from(row.u.typed.is_some()) + usize::from(row.mass.typed.is_some()));
    let typed: usize = typed.sum();
    if typed > 0 {
        out.push(Message::new(
            format!("{typed} {} typed.", plural(typed, "value is", "values are")),
            format!(
                "{typed} {} eingetragen.",
                plural(typed, "Wert ist", "Werte sind")
            ),
        ));
    }
    let mut lacking: Vec<Message> = Vec::new();
    let mut dormer_windows = Vec::new();
    for row in rows {
        let Some(why) = &row.lacks else { continue };
        if matches!(row.source, Part::DormerWindow(..)) {
            if !dormer_windows.contains(&row.part) {
                dormer_windows.push(row.part.clone());
            }
            continue;
        }
        let own = Message::new(
            format!("{} ({})", row.part.en, why.en),
            format!("{} ({})", row.part.de, why.de),
        );
        if !lacking.contains(&own) {
            lacking.push(own);
        }
    }
    if !dormer_windows.is_empty() {
        let Message { en, de, .. } = joined(&dormer_windows);
        out.push(Message::new(
            format!("Without a U-value: {en}. You cannot enter a U-value for a dormer window. Work out its heat loss per degree separately (area × Uw in W/K)."),
            format!("Ohne U-Wert: {de}. Für Gaubenfenster lässt sich kein U-Wert eintragen. Wärmeverlust je Grad gesondert berechnen (Fläche × Uw in W/K)."),
        ));
    }
    if !lacking.is_empty() {
        let Message { en, de, .. } = joined(&lacking);
        out.push(Message::new(
            format!("Without a U-value: {en}. `envelopedata` takes one that is known."),
            format!("Ohne U-Wert: {de}. „hüllwerte“ trägt einen bekannten ein."),
        ));
    }
    if rows.iter().any(|row| row.border == Border::Heated) {
        out.push(Message::new(
            "The heat capacity inside of a part between two heated rooms is that of both sides together, each up to half of the thickness.",
            "Bei einem Bauteil zwischen zwei beheizten Räumen ist die wirksame Speicherfähigkeit die beider Seiten zusammen, jede bis zur halben Dicke.",
        ));
    }
    out
}

/// What of the house the areas do not know.
fn say_house(plans: &Plans) -> Vec<Message> {
    let mut out = Vec::new();
    if roofs_of(plans).any(|roof| roof.rules.collar_ties.is_some() && roof.layers.ceiling.is_none())
    {
        out.push(Message::new(
            "A roof with collar ties counts up to the ridge; the ceiling at the ties is not in the list.",
            "Ein Dach mit Kehlbalken zählt bis zum First; die Decke an den Kehlbalken steht nicht in der Liste.",
        ));
    }
    out
}

fn omitted_timberwalls(doc: &Doc, missing: bool) -> Option<Message> {
    let mut framed: Vec<u32> = doc
        .constructions
        .iter()
        .filter_map(|own| {
            let Recipe::Timberwall(wall) = &own.recipe else {
                return None;
            };
            Some(wall.number)
        })
        .collect();
    if framed.is_empty() {
        None
    } else {
        framed.sort_unstable();
        let numbers = framed
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let count = framed.len();
        let (en, de) = if missing {
            (
                " A U-value cannot yet be entered for a timber-framed wall, so the total stays open.",
                " Für eine Fachwerkwand lässt sich noch kein U-Wert eingeben, deshalb bleibt die Summe offen.",
            )
        } else {
            ("", "")
        };
        Some(Message::new(
            format!(
                "Not in the list: timber-framed {} {numbers}.{en}",
                plural(count, "wall", "walls")
            ),
            format!(
                "Nicht in der Liste: {} {numbers}.{de}",
                plural(count, "Fachwerkwand", "Fachwerkwände")
            ),
        ))
    }
}

/// Walls that are in the list with a part of theirs only.
fn say_partly(partly: &[(u32, f64)]) -> Option<Message> {
    let walls = partly.iter().map(|(wall, area)| {
        let area = |language| number(square_metres(*area), 2, language);
        Message::new(
            format!("wall {wall} without {} m²", area(Language::English)),
            format!("Wand {wall} ohne {} m²", area(Language::German)),
        )
    });
    let walls: Vec<Message> = walls.collect();
    let Message { en, de, .. } = joined(&walls);
    (!walls.is_empty()).then(|| {
        Message::new(
            format!("Only partly in the list, as no heated room borders on the rest: {en}."),
            format!(
                "Nur zum Teil in der Liste, weil der Rest an keinen beheizten Raum grenzt: {de}."
            ),
        )
    })
}

/// How many parts no heated room borders on, and typed bodies by their names.
fn say_left_out(drawn: &Drawn<'_>, left_out: &[Part]) -> Vec<Message> {
    let is_body = |own: &&Part| matches!(own, Part::Body(_));
    let count = left_out.iter().filter(|own| !is_body(own)).count();
    let mut out = Vec::new();
    if count > 0 {
        out.push(Message::new(
            format!(
                "{count} {} no heated room and {} not in the list.",
                plural(
                    count,
                    "wall, floor or roof borders on",
                    "walls, floors and roofs border on"
                ),
                plural(count, "is", "are"),
            ),
            format!(
                "{count} {} an keinen beheizten Raum und {} nicht in der Liste.",
                plural(
                    count,
                    "Bauteil (Wand, Decke oder Dach) grenzt",
                    "Bauteile (Wände, Decken, Dächer) grenzen"
                ),
                plural(count, "steht", "stehen"),
            ),
        ));
    }
    let bodies = left_out.iter().filter(is_body);
    let bodies: Vec<Message> = bodies
        .filter_map(|own| Some(drawn.named(*own)?.part))
        .collect();
    if !bodies.is_empty() {
        let Message { en, de, .. } = joined(&bodies);
        out.push(Message::new(
            format!("Bodies with typed values that border on no heated room: {en}."),
            format!("Körper mit eingetragenen Werten, die an keinen beheizten Raum grenzen: {de}."),
        ));
    }
    out
}
