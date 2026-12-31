//! Insulation and membranes to order: `list.insulation` says how much of each the walls, floors and roofs take, on request for
//! each element or as pieces to cut between the timbers. Where it lies comes from `insulation_rooms.rs`, and what the
//! timbers leave of a room is worked out as for the weight of an element. Specification: `docs/specs/lists.md`, section 3.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use frato_command::{
    Cell, Choice, CommandError, CommandGroup, CommandSpec, Fallback, InsulationBy,
    InsulationChoice, Language, ListView, Message, Outcome, ParamKind, PartFilter, Text, number,
};
use frato_floor::laying::Field;
use frato_geom::DVec2;
use frato_lists::{Align, Filter, ListTable, RowKind, TableColumn, TableRow};
use frato_materials::{Filling, Price, Unit};
use frato_timber::ElementId;
use serde_json::{Value, json};

use crate::commands::refused;
use crate::insulation::{Bay, CRACK, Filled, field};
use crate::insulation_rooms::{Place, Room, is_floor, order_of, united};
use crate::lists::{GROUP, LANGUAGE, Listed, groups, shown, typed};
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::{choice, p, spec, t};
use crate::storey_names::IN_STOREY;
use crate::views::{IN_VIEW, PARTS, among};

/// By this name `list.export` knows it.
pub(crate) const INSULATION_LIST: &str = "insulation";

const USUAL_OVERLAP: f64 = 100.0;
/// A narrower piece is not cut, in millimetres.
const NARROWEST: f64 = 10.0;
/// Nor is a smaller one, in square millimetres.
const SMALLEST: f64 = 10_000.0;
/// Less than a cubic centimetre is a rounding.
const NOTHING: f64 = 1_000.0;
/// An edge runs with the sides of a piece if it leaves them by less, in radians.
const SQUARE: f64 = 0.01;
/// A shorter edge does not make a piece oblique, in millimetres.
const SHORTEST_EDGE: f64 = 20.0;
/// What is cut off a rectangle beside its edges is a notch if it is larger, in square millimetres.
const NOTCH: f64 = 1_000.0;
/// Over a shorter gap in a face, such as a door, the strips of a membrane run on, in millimetres.
const GAP: f64 = 2_000.0;
/// More strips than this lie on no face.
const MOST_STRIPS: f64 = 10_000.0;
/// Most names that a note has.
const MOST_NAMED: usize = 10;

static BY: [Choice; 3] = [
    choice("material", "material and thickness", "Material und Dicke"),
    choice("element", "elements", "Elementen"),
    Choice {
        key: "bay",
        label: Text::new("pieces between the timbers", "Zuschnitt im Gefach"),
        also: &["gefach", "piece", "zuschnitt"],
    },
];

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "list.insulation" => session.list_insulation(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

static SPECS: &[CommandSpec] = &[spec(
    "list.insulation",
    t("insulationlist", "dämmliste"),
    t("Insulation and membranes", "Dämmung und Folien"),
    t(
        "Says how much insulation and membrane the walls, floors and roofs take: area, volume and weight without the timbers and openings, and for membranes the length of the rolls. `by=bay` gives the pieces to cut between the timbers.",
        "Sagt, wie viel Dämmung und Folie Wände, Decken und Dächer brauchen: Fläche, Volumen und Gewicht ohne Hölzer und Öffnungen, bei Folien die Länge der Rollen. „nach=gefach“ gibt die Zuschnitte zwischen den Hölzern.",
    ),
    CommandGroup::List,
    None,
    &[
        p(
            "by",
            "Rows by",
            "Zeilen nach",
            ParamKind::Choice(&BY),
            Fallback::Text("material"),
        ),
        p(
            "roll",
            "Roll width (where the material does not say it)",
            "Rollenbreite (wenn sie nicht beim Material steht)",
            ParamKind::Length,
            Fallback::Optional,
        ),
        p(
            "overlap",
            "Overlap (of the strips of a membrane)",
            "Überlappung (der Folienbahnen)",
            ParamKind::Length,
            Fallback::Number(USUAL_OVERLAP),
        ),
        p(
            "oversize",
            "Oversize (of the pieces between the timbers, each way)",
            "Übermaß (der Zuschnitte, in Breite und Höhe)",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
        p(
            "waste",
            "Waste % (in columns of its own)",
            "Verschnitt % (in eigenen Spalten)",
            ParamKind::Number,
            Fallback::Number(0.0),
        ),
        GROUP,
        IN_STOREY,
        IN_VIEW,
        PARTS,
        p("path", "File", "Datei", ParamKind::Path, Fallback::Required),
        LANGUAGE,
    ],
)];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Insulation,
    Membrane,
}

/// By what a material is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OrderBy {
    Area,
    /// It is blown or poured in.
    Weight,
    /// The name of the material does not say it.
    Unsaid,
    /// From rolls.
    Length,
}

impl OrderBy {
    fn text(self) -> Text {
        match self {
            Self::Area => t("area", "Fläche"),
            Self::Weight => t("weight or volume", "Gewicht oder Volumen"),
            Self::Unsaid => t("area, volume or weight", "Fläche, Volumen oder Gewicht"),
            Self::Length => t("length of the roll", "Rollenlänge"),
        }
    }
}

/// A row that is more than one material and thickness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    /// A piece to cut as it is printed: with its sides in millimetres, its angle in tenths of a degree, and whether it is
    /// notched. What looks the same in the list is one row.
    Piece([i64; 3], bool),
    /// All of it, or a layer over a whole face.
    All,
    /// What is too small for a piece.
    Rest,
}

/// What a row stands for, in the order of the rows.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct RowKey {
    place: Option<usize>,
    kind: Kind,
    material: String,
    /// In hundredths of a millimetre.
    thickness: i64,
    part: Part,
}

#[derive(Debug, Clone, Default)]
struct Sum {
    pieces: usize,
    /// In mm2 and mm3.
    area: f64,
    volume: f64,
    /// Width, height and angle of the largest piece, as it is cut.
    size: Option<([f64; 2], f64)>,
    /// How wide the roll is, and what is needed of it.
    roll: Option<(f64, f64)>,
    parts: BTreeSet<ElementId>,
}

/// What is ordered of a row, or what is in it: in mm2, mm3, kg and mm.
struct Amount {
    area: f64,
    volume: f64,
    weight: Option<f64>,
    length: Option<f64>,
    /// None if the row is not of pieces.
    pieces: Option<usize>,
}

/// A piece to cut between the timbers.
struct Cut {
    size: [f64; 2],
    angle: f64,
    is_notched: bool,
    volume: f64,
    thickness: f64,
}

struct Reckoned {
    table: ListTable,
    rows: Vec<Value>,
    notes: Vec<Message>,
}

fn tenths(value: f64) -> i64 {
    (value * 10.0).round() as i64
}

fn rounded(value: f64, decimals: i32) -> f64 {
    let step = 10_f64.powi(decimals);
    (value * step).round() / step
}

/// The sides of the box around an outline, and the angle of its longest oblique edge to the first of them, in degrees. 0 for
/// a rectangle.
fn sides_of(room: &Filled) -> ([f64; 2], f64) {
    let corners = room.outline.outer();
    let start = (DVec2::MAX, DVec2::MIN);
    let (low, high) = corners.iter().fold(start, |(low, high), corner| {
        (low.min(*corner), high.max(*corner))
    });
    let nexts = corners.iter().cycle().skip(1);
    let edges = corners.iter().zip(nexts).map(|(a, b)| (*b - *a).abs());
    let oblique = edges.filter_map(|edge| {
        let angle = edge.y.atan2(edge.x);
        let is_oblique = angle > SQUARE && angle < std::f64::consts::FRAC_PI_2 - SQUARE;
        let length = edge.length();
        (is_oblique && length > SHORTEST_EDGE).then_some((length, angle))
    });
    let longest = oblique.max_by(|a, b| a.0.total_cmp(&b.0));
    // The timbers beside it were taken a trifle wider.
    let size = high - low;
    (
        [rounded(size.x, 3), rounded(size.y, 3)],
        longest.map_or(0.0, |(_, angle)| angle.to_degrees()),
    )
}

/// How much of a roll a face takes: strips side by side along it from its lower edge up, each as long as the face is there.
/// Over a short gap it runs on, and behind a longer one it begins anew.
/// None if that would be too many.
fn strips(face: &Field, [roll, overlap]: [f64; 2], is_turned: bool) -> Option<f64> {
    let turn = |point: DVec2| {
        if is_turned {
            DVec2::new(point.y, point.x)
        } else {
            point
        }
    };
    let (low, high) = (turn(face.low), turn(face.high));
    let step = roll - overlap;
    // A face that is wider by a rounding takes no strip more.
    let count = ((high.y - low.y - overlap - 0.01) / step).ceil().max(1.0);
    if step <= 0.0 || count > MOST_STRIPS {
        return None;
    }
    let mut length = 0.0;
    for strip in 0..count as u32 {
        let from = low.y + f64::from(strip) * step;
        let around = [
            [low.x - 1.0, from],
            [high.x + 1.0, from],
            [high.x + 1.0, from + roll],
            [low.x - 1.0, from + roll],
        ];
        let mut around = around.map(|own| turn(DVec2::from_array(own))).to_vec();
        if is_turned {
            around.reverse();
        }
        let own = face.within(&[around]);
        let stretches = own.rings().into_iter().map(|ring| {
            let along = ring.into_iter().map(|point| turn(point).x);
            along.fold((f64::MAX, f64::MIN), |(from, to), x| {
                (from.min(x), to.max(x))
            })
        });
        let mut stretches: Vec<(f64, f64)> = stretches.collect();
        stretches.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut end = f64::NEG_INFINITY;
        for (from, to) in stretches {
            let from = if from - end <= GAP { end } else { from };
            length += (to - from).max(0.0);
            end = end.max(to);
        }
    }
    Some(length)
}

fn column(key: &str, en: &str, de: &str, unit: &str, align: Align, sums: bool) -> TableColumn {
    TableColumn {
        key: key.to_owned(),
        label: Message::new(en, de),
        unit: unit.to_owned(),
        align,
        sums,
        width: None,
    }
}

fn cell(value: Option<f64>, decimals: u8) -> Cell {
    value.map_or(Cell::Empty, |value| Cell::Number { value, decimals })
}

/// By what the names of a material say that it is ordered. None if they do not say it.
fn said_order(names: &[&str]) -> Option<OrderBy> {
    let names: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
    let has = |parts: &[&str]| {
        let mut own = names.iter();
        own.any(|name| parts.iter().any(|part| name.contains(part)))
    };
    // Short words are in others too: `lose` is in cellulose.
    let words = names
        .iter()
        .flat_map(|name| name.split(|own: char| !own.is_alphanumeric()));
    let words: Vec<&str> = words.collect();
    let is_word = |all: &[&str]| words.iter().any(|own| all.contains(own));
    let begins = |all: &[&str]| {
        words
            .iter()
            .any(|own| all.iter().any(|one| own.starts_with(one)))
    };
    let is_blown = has(&["einblas", "blown", "schütt"]) || begins(&["loose"]) || is_word(&["lose"]);
    let is_flat = has(&[
        "matte",
        "batt",
        "filz",
        "felt",
        "platte",
        "board",
        "rolle",
        "klemm",
        "mineral",
        "glaswolle",
        "steinwolle",
        "glass wool",
        "stone wool",
        "holzfaser",
        "wood fibre",
    ]) || is_word(&["mat", "mats", "roll", "rolls"])
        || begins(&["eps", "xps", "pur", "pir"]);
    if is_blown {
        Some(OrderBy::Weight)
    } else if is_flat {
        Some(OrderBy::Area)
    } else {
        has(&["zellulose", "cellulose"]).then_some(OrderBy::Weight)
    }
}

/// The first of these names, and a sign if there are more.
fn few(names: &[impl AsRef<str>]) -> String {
    let more = if names.len() > MOST_NAMED {
        ", …"
    } else {
        ""
    };
    let names: Vec<&str> = names.iter().take(MOST_NAMED).map(AsRef::as_ref).collect();
    format!("{}{more}", names.join(", "))
}

/// What a price of a material comes to for an amount. None if it goes by something that the row does not have.
fn price_of(price: Price, amount: &Amount) -> Option<f64> {
    let count = match price.unit {
        Unit::CubicMetre => amount.volume / 1e9,
        Unit::SquareMetre => amount.area / 1e6,
        Unit::Metre => amount.length? / 1e3,
        Unit::Piece => amount.pieces? as f64,
    };
    Some(price.amount * count)
}

pub(crate) fn no_insulation() -> CommandError {
    refused(
        "There is no insulation and no membrane here. What a wall has between its studs is said by its layers, for example `studs 160 C24 + Mineral wool 035`.",
        "Hier gibt es keine Dämmung und keine Folie. Was eine Wand zwischen den Ständern hat, sagen ihre Schichten, zum Beispiel `ständer 160 C24 + Mineralwolle 035`.",
    )
}

fn checked(choice: &InsulationChoice) -> Result<(), CommandError> {
    let overlap = choice.overlap.unwrap_or(USUAL_OVERLAP);
    if choice.roll.is_some_and(|roll| roll <= overlap) {
        return Err(bad(
            "roll",
            format!("must be wider than the overlap of {overlap} mm"),
            format!("Die Rolle muss breiter sein als die Überlappung von {overlap} mm"),
        ));
    }
    if choice
        .waste
        .is_some_and(|waste| !(0.0..=100.0).contains(&waste))
    {
        return Err(bad(
            "waste",
            "must be from 0 to 100 per cent",
            "Der Verschnitt muss von 0 bis 100 Prozent sein",
        ));
    }
    for (name, value) in [("overlap", choice.overlap), ("oversize", choice.oversize)] {
        if value.is_some_and(|value| !(0.0..=1000.0).contains(&value)) {
            return Err(bad(
                name,
                "must be from 0 to 1000 mm",
                "Erlaubt sind 0 bis 1000 mm",
            ));
        }
    }
    Ok(())
}

impl Session {
    fn list_insulation(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let by = args.choice("by");
        let by = InsulationBy::ALL
            .into_iter()
            .find(|own| Some(own.key()) == by);
        let choice = InsulationChoice {
            by: by.unwrap_or_default(),
            roll: typed(args, "roll"),
            overlap: typed(args, "overlap"),
            oversize: typed(args, "oversize"),
            waste: typed(args, "waste"),
        };
        let only = self.parts_meant(among(args), args.text("storey"), args.text("view"))?;
        let language = self.list_language(args);
        let list = self.reckoned(&choice, only.as_ref(), args.text("group"), language)?;
        if list.rows.is_empty() {
            return Err(no_insulation());
        }
        self.write_list(
            Path::new(need(args.text("path"), "path")?),
            &list.table,
            args,
        )?;
        Ok(Outcome {
            value: json!({ "rows": list.rows }),
            notes: list.notes,
            ..Outcome::default()
        })
    }

    /// The same for the window.
    pub(crate) fn insulation_view(
        &self,
        choice: &InsulationChoice,
        only: PartFilter<'_>,
    ) -> Result<ListView, CommandError> {
        let parts = self.parts_meant(only.among, only.storey, only.view)?;
        let list = self.reckoned(choice, parts.as_ref(), only.group, self.csv.language)?;
        let notes = list.table.head.iter().cloned().chain(list.notes).collect();
        Ok(shown(list.table, notes, self.csv.language))
    }

    /// The same as one of the lists of `list.export`, with everything as usual.
    pub(crate) fn insulation_table(
        &self,
        only: Option<&BTreeSet<ElementId>>,
        args: &Args,
    ) -> Result<Listed, CommandError> {
        let is_by_element = args.flag("by_element") == Some(true);
        let choice = InsulationChoice {
            by: if is_by_element {
                InsulationBy::Element
            } else {
                InsulationBy::Material
            },
            ..InsulationChoice::default()
        };
        let list = self.reckoned(&choice, only, args.text("group"), self.list_language(args))?;
        Ok(Listed {
            table: list.table,
            elements: None,
            notes: list.notes,
        })
    }

    /// None if it is neither insulation nor a membrane. `called` is what somebody called it, and `is_layer` says that it
    /// lies over the timbers and not between them.
    fn kind_of(&self, name: &str, called: Option<Filling>, is_layer: bool) -> Option<Kind> {
        let is_membrane = || self.materials.physics(name).is_foil;
        if called == Some(Filling::Insulation) {
            return Some(Kind::Insulation);
        }
        match self.materials.look(name).filling {
            Filling::Insulation => Some(Kind::Insulation),
            Filling::Membrane => Some(Kind::Membrane),
            _ if is_membrane() || called == Some(Filling::Membrane) => Some(Kind::Membrane),
            // Whatever somebody puts between the timbers fills the room.
            _ if !is_layer => Some(Kind::Insulation),
            _ => {
                let name = name.to_lowercase();
                let is_named = ["dämm", "daemm", "insul"]
                    .iter()
                    .any(|own| name.contains(own));
                is_named.then_some(Kind::Insulation)
            }
        }
    }

    /// Whether it is insulation. `layer`: that it lies over the timbers, and what somebody called it.
    pub(crate) fn is_insulation(&self, material: &str, layer: Option<Option<Filling>>) -> bool {
        self.kind_of(material, layer.flatten(), layer.is_some()) == Some(Kind::Insulation)
    }

    /// Goes by the names of the material: what somebody called it, and else those of its row. Mats are made of cellulose too.
    fn order_by(&self, material: &str) -> OrderBy {
        let row = self.materials.find(material).map(|(row, _)| row);
        let of_row = row.into_iter().flat_map(|row| [&row.name, &row.name_de]);
        let of_row: Vec<&str> = of_row.map(String::as_str).collect();
        let said = said_order(&[material]).or_else(|| said_order(&of_row));
        said.unwrap_or(OrderBy::Unsaid)
    }

    /// How much larger than its room a piece is cut. What is blown in is not cut.
    fn larger(&self, material: &str, choice: &InsulationChoice) -> f64 {
        if self.order_by(material) == OrderBy::Weight {
            0.0
        } else {
            choice.oversize.unwrap_or(0.0)
        }
    }

    /// How wide a roll of a membrane is.
    fn roll_of(&self, material: &str, choice: &InsulationChoice) -> Option<f64> {
        let row = self.materials.find(material).map(|(row, _)| row);
        let sheet = row.and_then(|row| row.sheets.first());
        let own = sheet.map(|[length, width]| length.min(*width));
        own.filter(|own| *own > 0.0).or(choice.roll)
    }

    fn reckoned(
        &self,
        choice: &InsulationChoice,
        only: Option<&BTreeSet<ElementId>>,
        group: Option<&str>,
        language: Language,
    ) -> Result<Reckoned, CommandError> {
        checked(choice)?;
        self.wait_for_solids()?;
        let groups = groups(group);
        let meant = if only.is_none() && groups.is_empty() {
            None
        } else {
            let filter = Filter {
                groups,
                ..Filter::default()
            };
            let (items, _) = self.list_items(only, language)?;
            let items = items.iter().filter(|item| filter.takes(item));
            let ids: BTreeSet<ElementId> = items.map(|item| ElementId(item.part.id)).collect();
            Some(ids)
        };
        let doc = self.history.state();
        let mut meant = meant;
        let mut note = None;
        if !doc.building.is_empty() {
            let ids = meant.get_or_insert_with(|| doc.model.elements().map(|(id, _)| id).collect());
            let (left, word) = doc.output("purchase", ids.iter().copied());
            ids.retain(|id| !left.contains(id));
            note = word;
        }
        let mut all = self.rooms_to_fill(meant.as_ref(), language)?;
        // In the order in which the elements are put up.
        let mut order: Vec<usize> = (0..all.places.len()).collect();
        order.sort_by_key(|at| all.places.get(*at).map(order_of));
        let mut rank = vec![0; order.len()];
        for (place, at) in order.iter().enumerate() {
            if let Some(own) = rank.get_mut(*at) {
                *own = place;
            }
        }

        let overlap = choice.overlap.unwrap_or(USUAL_OVERLAP);
        let mut sums: BTreeMap<RowKey, Sum> = BTreeMap::new();
        let mut others: BTreeSet<String> = BTreeSet::new();
        let mut unweighed: BTreeSet<&str> = BTreeSet::new();
        let mut lost: BTreeSet<String> = BTreeSet::new();
        let mut faces: BTreeMap<(RowKey, usize), Vec<usize>> = BTreeMap::new();
        let rooms = std::mem::take(&mut all.rooms);
        for (at, room) in rooms.iter().enumerate() {
            let kind = self.kind_of(&room.filled.material, room.called, room.is_layer);
            let Some(kind) = kind else {
                others.insert(room.filled.material.clone());
                continue;
            };
            let by_element = choice.by == InsulationBy::Element;
            let key = RowKey {
                place: by_element.then(|| rank.get(room.place).copied().unwrap_or_default()),
                kind,
                material: room.filled.material.clone(),
                thickness: (room.filled.thickness * 100.0).round() as i64,
                part: Part::All,
            };
            let parts = all.places.get(room.place).map(|own| &own.parts);
            let parts = || parts.into_iter().flatten().copied();
            if kind == Kind::Membrane {
                let sum = sums.entry(key.clone()).or_default();
                sum.area += field(&room.filled.outline).area();
                sum.parts.extend(parts());
                faces.entry((key, room.face)).or_default().push(at);
                continue;
            }
            let Some((volume, _)) = self.left_of(&room.filled, &room.near)? else {
                continue;
            };
            if !room.is_weighed {
                unweighed.insert(&room.filled.material);
            }
            let thickness = room.filled.thickness;
            let bays = if room.is_layer && choice.by != InsulationBy::Bay {
                Vec::new()
            } else {
                match self.bays_of(&room.filled, &room.near) {
                    Err(CommandError::Refused(_)) => {
                        lost.extend(all.places.get(room.place).map(|own| own.name.clone()));
                        continue;
                    }
                    bays => bays?,
                }
            };
            // A layer that no timber divides is no piece to cut.
            let is_whole = room.is_layer && bays.len() < 2;
            let mut pieces = Vec::new();
            let mut count = 0;
            if !is_whole {
                for Bay {
                    filled: bay,
                    is_thinner,
                    near,
                } in &bays
                {
                    let (size, angle) = sides_of(bay);
                    let around = field(&bay.outline).area();
                    // Wider shadows take a strip off the boundary. Allow for that strip
                    // and rounding at its corners in both tests, not in the quantities.
                    let girth = |ring: &[DVec2]| {
                        ring.iter()
                            .zip(ring.iter().cycle().skip(1))
                            .map(|(a, b)| a.distance(*b))
                            .sum::<f64>()
                    };
                    let boundary = girth(bay.outline.outer())
                        + bay
                            .outline
                            .holes()
                            .iter()
                            .map(|hole| girth(hole))
                            .sum::<f64>();
                    let minimum = SMALLEST - (CRACK + 1e-6) * boundary;
                    if size[0].min(size[1]) < NARROWEST || around < minimum {
                        continue;
                    }
                    if choice.by != InsulationBy::Bay && !is_thinner {
                        count += 1;
                        continue;
                    }
                    let left = self.left_of(bay, near)?;
                    let volume = left.map_or(0.0, |(volume, _)| volume);
                    // Behind a lintel it is as thick as the timbers leave it.
                    let thickness = if *is_thinner {
                        volume / around
                    } else {
                        thickness
                    };
                    if thickness >= NARROWEST && volume / thickness >= minimum {
                        pieces.push(Cut {
                            size,
                            angle,
                            is_notched: size[0] * size[1] - around > NOTCH,
                            volume,
                            thickness,
                        });
                    }
                }
            }
            if choice.by != InsulationBy::Bay || is_whole {
                // What is thinner is ordered in its own thickness.
                let thinner: f64 = pieces.iter().map(|own| own.volume).sum();
                let share = (volume / thinner.max(1.0)).min(1.0);
                let volume = volume - thinner * share;
                for own in pieces {
                    let sum = sums.entry(RowKey {
                        thickness: (own.thickness * 10.0).round() as i64 * 10,
                        ..key.clone()
                    });
                    let sum = sum.or_default();
                    sum.pieces += 1;
                    sum.volume += own.volume * share;
                    sum.area += own.volume * share / own.thickness;
                    sum.parts.extend(parts());
                }
                if volume <= NOTHING {
                    continue;
                }
                let sum = sums.entry(key).or_default();
                sum.pieces += if is_whole { 1 } else { count };
                sum.volume += volume;
                sum.area += volume / thickness;
                sum.parts.extend(parts());
                continue;
            }
            // Where the sides of a piece lean apart it can be a trifle smaller than its middle says.
            let all_pieces: f64 = pieces.iter().map(|own| own.volume).sum();
            let share = (volume / all_pieces.max(1.0)).min(1.0);
            let larger = self.larger(&key.material, choice);
            let mut rest = volume;
            for own in pieces {
                let volume = own.volume * share;
                rest -= volume;
                let (thickness, angle) = (own.thickness, own.angle);
                let size = own.size.map(|side| side + larger);
                let sides = size.map(|side| -side.round() as i64);
                let is_notched = own.is_notched && angle == 0.0;
                let part = Part::Piece([sides[0], sides[1], tenths(angle)], is_notched);
                let sum = sums.entry(RowKey {
                    part,
                    thickness: (thickness * 100.0).round() as i64,
                    ..key.clone()
                });
                let sum = sum.or_default();
                sum.pieces += 1;
                sum.volume += volume;
                sum.area += volume / thickness;
                let before = sum.size.map_or([0.0; 2], |(size, _)| size);
                sum.size = Some(([size[0].max(before[0]), size[1].max(before[1])], angle));
                sum.parts.extend(parts());
            }
            if rest > NOTHING {
                let part = Part::Rest;
                let sum = sums.entry(RowKey { part, ..key }).or_default();
                sum.volume += rest;
                sum.area += rest / thickness;
                sum.parts.extend(parts());
            }
        }

        let mut unrolled: BTreeSet<String> = BTreeSet::new();
        for ((key, _), own) in faces {
            let Some(roll) = self.roll_of(&key.material, choice) else {
                unrolled.insert(key.material.clone());
                continue;
            };
            if roll <= overlap {
                unrolled.insert(key.material.clone());
                continue;
            }
            let own: Vec<&Room> = own.iter().filter_map(|at| rooms.get(*at)).collect();
            let place = own.first().and_then(|own| all.places.get(own.place));
            let Some(face) = united(own.iter().map(|own| &own.filled)) else {
                continue;
            };
            let size = face.high - face.low;
            let is_turned = place.is_some_and(is_floor) && size.y > size.x;
            let length = strips(&face, [roll, overlap], is_turned);
            let length = length.ok_or_else(|| {
                bad(
                    "roll",
                    "leaves too little beside the overlap",
                    "Neben der Überlappung bleibt zu wenig von der Rolle",
                )
            })?;
            if let Some(sum) = sums.get_mut(&key) {
                let (_, all) = sum.roll.get_or_insert((roll, 0.0));
                *all += length;
            }
        }
        let places: Vec<&Place> = order.iter().filter_map(|at| all.places.get(*at)).collect();
        let mut list = self.table_of(&sums, &places, choice, language);
        list.table.head = head(choice, &sums, &unrolled);
        list.notes
            .extend(self.remarks(&sums, &others, &all.unsaid, only.is_none()));
        list.notes.extend(not_weighed(&unweighed));
        // Whoever has only the file in hand has to know it too.
        let lost = left_out(&lost);
        list.table.notes.extend(lost.clone());
        list.notes.extend(lost);
        if list.rows.is_empty()
            && let Some(message) = note
        {
            return Err(CommandError::Refused(message));
        }
        list.notes.extend(note);
        Ok(list)
    }

    fn table_of(
        &self,
        sums: &BTreeMap<RowKey, Sum>,
        places: &[&Place],
        choice: &InsulationChoice,
        language: Language,
    ) -> Reckoned {
        let more = 1.0 + choice.waste.unwrap_or(0.0) / 100.0;
        let (left, right) = (Align::Left, Align::Right);
        let columns = [
            column("number", "No.", "Nr.", "", right, false),
            column("element", "Element", "Element", "", left, false),
            column("kind", "Kind", "Art", "", left, false),
            column("material", "Material", "Material", "", left, false),
            column("thickness", "Thickness", "Dicke", "mm", right, false),
            column("pieces", "Pieces", "Anzahl", "", right, false),
            column("width", "Width", "Breite", "mm", right, false),
            column(
                "height",
                "Height or length",
                "Höhe oder Länge",
                "mm",
                right,
                false,
            ),
            column(
                "angle",
                "Angle to the width",
                "Winkel zur Breite",
                "°",
                right,
                false,
            ),
            column("area", "Net area", "Fläche netto", "m²", right, false),
            column("volume", "Net volume", "Volumen netto", "m³", right, true),
            column("weight", "Net weight", "Gewicht netto", "kg", right, true),
            column(
                "roll_width",
                "Roll width",
                "Rollenbreite",
                "mm",
                right,
                false,
            ),
            column(
                "roll_length",
                "Roll length",
                "Rollenlänge",
                "m",
                right,
                false,
            ),
            column(
                "roll_area",
                "Area of the roll",
                "Rollenfläche",
                "m²",
                right,
                false,
            ),
            column("order_by", "Ordered by", "Bestellt nach", "", left, false),
            column(
                "order_area",
                "Area with waste",
                "Fläche mit Verschnitt",
                "m²",
                right,
                false,
            ),
            column(
                "order_volume",
                "Volume with waste",
                "Volumen mit Verschnitt",
                "m³",
                right,
                false,
            ),
            column(
                "order_weight",
                "Weight with waste",
                "Gewicht mit Verschnitt",
                "kg",
                right,
                false,
            ),
            column(
                "order_length",
                "Roll length with waste",
                "Rollenlänge mit Verschnitt",
                "m",
                right,
                false,
            ),
            column("price", "Price", "Preis", "", right, true),
            column(
                "order_price",
                "Order price",
                "Bestellpreis",
                "",
                right,
                true,
            ),
            column("unpriced", "Without price", "Ohne Preis", "", right, true),
            column("remark", "Remark", "Bemerkung", "", left, false),
        ];
        let has_prices = self.materials.has_prices();
        // An order column is for the whole order, including unchanged amounts.
        let has_order = more > 1.0 || sums.values().any(|sum| sum.roll.is_some());
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        let mut values = Vec::new();
        for (key, sum) in sums {
            let density = self.materials.weigh(&key.material);
            let is_membrane = key.kind == Kind::Membrane;
            let density = density.filter(|_| !is_membrane);
            let weight = density.map(|density| sum.volume * density * 1e-9);
            let by = match (is_membrane, sum.roll) {
                (true, Some(_)) => OrderBy::Length,
                (true, None) => OrderBy::Area,
                _ => self.order_by(&key.material),
            };
            // In a roll and with the waste.
            let is_piece = matches!(key.part, Part::Piece(..));
            let net = Amount {
                area: sum.area,
                volume: sum.volume,
                weight,
                length: None,
                pieces: is_piece.then_some(sum.pieces),
            };
            let length = sum.roll.map(|(_, length)| length * more);
            let ordered = Amount {
                area: sum.roll.map_or(sum.area, |(width, length)| width * length) * more,
                volume: sum.volume * more,
                weight: weight.map(|own| own * more),
                length,
                pieces: is_piece.then_some(sum.pieces),
            };
            let has_waste = more > 1.0;
            let is_by = |all: &[OrderBy]| has_waste && all.contains(&by);
            // Membranes have an area but no measured volume. Zero would mean free.
            let price = self
                .materials
                .price(&key.material)
                .filter(|price| !is_membrane || price.unit != Unit::CubicMetre);
            let net_price = price.and_then(|price| price_of(price, &net));
            let order_price = price.and_then(|price| price_of(price, &ordered));
            let place = key.place.and_then(|at| places.get(at));
            let cut = sum.size;
            let angle = cut.map(|(_, angle)| angle).filter(|angle| *angle > 0.0);
            let thickness = key.thickness as f64 / 100.0;
            let kind = match key.kind {
                Kind::Insulation => t("Insulation", "Dämmung"),
                Kind::Membrane => t("Membrane", "Folie"),
            };
            let remark = match key.part {
                Part::Rest => t("small corners, not cut", "kleine Ecken, kein Zuschnitt"),
                Part::All if choice.by == InsulationBy::Bay && !is_membrane => {
                    t("over the whole face", "über die ganze Fläche")
                }
                _ if angle.is_some() => t("oblique: the box around it", "schräg: Rechteck darum"),
                Part::Piece(_, true) => {
                    t("notched: the box around it", "ausgeklinkt: Rechteck darum")
                }
                _ => t("", ""),
            };
            let words = |text: &str| {
                if text.is_empty() {
                    Cell::Empty
                } else {
                    Cell::Text(text.to_owned())
                }
            };
            let square = 1e-6;
            let pieces = (sum.pieces > 0).then_some(sum.pieces);
            let unpriced = has_prices && net_price.or(order_price).is_none();
            let thickness_decimals = if (thickness - thickness.round()).abs() < 1e-6 {
                0
            } else {
                2
            };
            rows.push(vec![
                place
                    .and_then(|own| own.number)
                    .map_or(Cell::Empty, |own| Cell::Integer(i64::from(own))),
                place.map_or(Cell::Empty, |own| Cell::Text(own.name.clone())),
                words(kind.get(language)),
                words(&key.material),
                cell(Some(thickness), thickness_decimals),
                pieces.map_or(Cell::Empty, |own| Cell::Integer(own as i64)),
                cell(cut.map(|(size, _)| size[0]), 0),
                cell(cut.map(|(size, _)| size[1]), 0),
                cell(angle, 1),
                cell(Some(sum.area * square), 2),
                cell((!is_membrane).then_some(sum.volume * 1e-9), 3),
                cell(weight, 1),
                cell(sum.roll.map(|(width, _)| width), 0),
                cell(sum.roll.map(|(_, length)| length * 1e-3), 2),
                cell(sum.roll.map(|(width, length)| width * length * square), 2),
                words(by.text().get(language)),
                cell(
                    is_by(&[OrderBy::Area, OrderBy::Unsaid]).then_some(ordered.area * square),
                    2,
                ),
                cell(
                    is_by(&[OrderBy::Weight, OrderBy::Unsaid]).then_some(ordered.volume * 1e-9),
                    3,
                ),
                cell(
                    ordered
                        .weight
                        .filter(|_| is_by(&[OrderBy::Weight, OrderBy::Unsaid])),
                    1,
                ),
                cell(length.filter(|_| has_waste).map(|length| length * 1e-3), 2),
                cell(net_price, 2),
                cell(order_price.filter(|_| has_order), 2),
                if unpriced {
                    Cell::Integer(1)
                } else {
                    Cell::Empty
                },
                words(remark.get(language)),
            ]);
            values.push(json!({
                "element_number": place.and_then(|own| own.number),
                "element": place.map(|own| &own.name),
                "kind": match key.kind {
                    Kind::Insulation => "insulation",
                    Kind::Membrane => "membrane",
                },
                "material": key.material,
                "thickness": thickness,
                "pieces": pieces,
                "width": cut.map(|(size, _)| rounded(size[0], 1)),
                "height": cut.map(|(size, _)| rounded(size[1], 1)),
                "angle": angle.map(|angle| rounded(angle, 1)),
                "area": rounded(sum.area * square, 4),
                "volume": (!is_membrane).then(|| rounded(sum.volume * 1e-9, 5)),
                "weight": weight.map(|own| rounded(own, 3)),
                "roll_width": sum.roll.map(|(width, _)| width),
                "roll_length": sum.roll.map(|(_, length)| rounded(length * 1e-3, 3)),
                "roll_area": sum.roll.map(|(width, length)| rounded(width * length * square, 4)),
                "order_by": match by {
                    OrderBy::Area => "area",
                    OrderBy::Weight => "weight",
                    OrderBy::Length => "length",
                    OrderBy::Unsaid => "unsaid",
                },
                "order_area": rounded(ordered.area * square, 4),
                "order_volume": (!is_membrane).then(|| rounded(ordered.volume * 1e-9, 5)),
                "order_weight": ordered.weight.map(|own| rounded(own, 3)),
                "order_length": length.map(|own| rounded(own * 1e-3, 3)),
                "price": net_price.map(|own| rounded(own, 2)),
                "order_price": order_price.filter(|_| has_order).map(|own| rounded(own, 2)),
                "is_rest": key.part == Part::Rest,
                "elements": sum.parts.iter().map(|id| id.0).collect::<Vec<_>>(),
            }));
        }

        // What no row fills is left out, and what adds up has its sum.
        let is_used = |at: usize| {
            let mut cells = rows.iter().filter_map(|row| row.get(at));
            cells.any(|own| !matches!(own, Cell::Empty))
        };
        let used: Vec<usize> = (0..columns.len()).filter(|at| is_used(*at)).collect();
        let total = |at: usize, sums: bool| {
            if !sums {
                return Cell::Empty;
            }
            let own = rows.iter().filter_map(|row| row.get(at));
            let own = own.filter_map(|cell| match cell {
                Cell::Number { value, decimals } => Some((*value, Some(*decimals))),
                Cell::Integer(value) => Some((*value as f64, None)),
                _ => None,
            });
            let sum = own.reduce(|a, b| (a.0 + b.0, a.1));
            match sum {
                Some((value, Some(decimals))) => Cell::Number { value, decimals },
                Some((value, None)) => Cell::Integer(value as i64),
                None => Cell::Empty,
            }
        };
        let columns: Vec<(usize, TableColumn)> = (columns.into_iter().enumerate())
            .filter(|(at, _)| used.contains(at))
            .collect();
        let mut totals: Vec<Cell> = columns
            .iter()
            .map(|(at, column)| total(*at, column.sums))
            .collect();
        let label = columns
            .iter()
            .position(|(_, own)| ["element", "kind"].contains(&own.key.as_str()));
        if let Some(own) = label.and_then(|at| totals.get_mut(at)) {
            *own = Cell::Text(t("Total", "Gesamt").get(language).to_owned());
        }
        if rows.is_empty() {
            totals.clear();
        }
        let rows = rows.into_iter().zip(sums.values()).map(|(cells, sum)| {
            let cells = cells.into_iter().enumerate();
            TableRow {
                kind: RowKind::Data,
                cells: cells
                    .filter(|(at, _)| used.contains(at))
                    .map(|(_, own)| own)
                    .collect(),
                elements: sum.parts.iter().map(|id| id.0).collect(),
            }
        });
        Reckoned {
            table: ListTable {
                title: Message::new("Insulation and membranes", "Dämmung und Folien"),
                rows: rows.collect(),
                columns: columns.into_iter().map(|(_, own)| own).collect(),
                totals,
                ..ListTable::default()
            },
            rows: values,
            notes: Vec::new(),
        }
    }

    /// What the list leaves out.
    fn remarks(
        &self,
        sums: &BTreeMap<RowKey, Sum>,
        others: &BTreeSet<String>,
        unsaid: &[[String; 2]],
        is_all: bool,
    ) -> Vec<Message> {
        let mut notes = Vec::new();
        let of_insulation = sums.keys().filter(|key| key.kind == Kind::Insulation);
        let unknown = of_insulation.filter(|key| self.materials.weigh(&key.material).is_none());
        let unknown: BTreeSet<String> = unknown.map(|key| key.material.clone()).collect();
        if !unknown.is_empty() {
            let names = few(&unknown.into_iter().collect::<Vec<_>>());
            notes.push(Message::new(
                format!("Without weight, because no material row knows the density: {names}."),
                format!("Ohne Gewicht, weil keine Materialzeile die Dichte kennt: {names}."),
            ));
        }
        if !others.is_empty() {
            let names = few(&others.iter().cloned().collect::<Vec<_>>());
            notes.push(Message::new(
                format!("Not in this list, because no material row says that it is insulation or a membrane: {names}. If it is, begin the layer with the word `insulation` or `membrane`, or set the kind of the material (`materialrow`)."),
                format!("Nicht in dieser Liste, weil keine Materialzeile sagt, dass es Dämmung oder Folie ist: {names}. Wenn doch: Beginne die Schicht mit dem Wort `dämmung` oder `folie`, oder leg die Art des Materials fest (`materialzeile`)."),
            ));
        }
        let model = &self.history.state().model;
        let drawn = model.elements().filter(|(_, own)| {
            let is_panel = matches!(own.kind, frato_timber::Kind::Panel { .. });
            let filling = self.materials.look(&own.attributes.material).filling;
            is_panel && filling == Filling::Insulation
        });
        let drawn: BTreeSet<String> = drawn
            .map(|(_, own)| own.attributes.material.trim().to_owned())
            .collect();
        if is_all && !drawn.is_empty() {
            let names = few(&drawn.into_iter().collect::<Vec<_>>());
            notes.push(Message::new(
                format!("Drawn as boards and therefore in the panel list and in “boards”, not here: {names}."),
                format!("Als Platten gezeichnet und deshalb in der Plattenliste und in „plattenzuschnitt“, nicht hier: {names}."),
            ));
        }
        if !unsaid.is_empty() {
            let en = few(&unsaid.iter().map(|[en, _]| en).collect::<Vec<_>>());
            let de = few(&unsaid.iter().map(|[_, de]| de).collect::<Vec<_>>());
            notes.push(Message::new(
                format!("Nothing is said about what is between the timbers of: {en}."),
                format!("Keine Angabe, was zwischen den Hölzern ist: {de}."),
            ));
        }
        notes
    }
}

/// The places with insulation whose pieces could not be worked out.
fn left_out(lost: &BTreeSet<String>) -> Option<Message> {
    let names = few(&lost.iter().cloned().collect::<Vec<_>>());
    (!lost.is_empty()).then(|| {
        Message::new(
            format!("The insulation between the timbers could not be divided into pieces, and some of it is missing in this list: {names}."),
            format!("Die Dämmung zwischen den Hölzern ließ sich nicht in Stücke teilen, und ein Teil davon fehlt in dieser Liste: {names}."),
        )
        .warning()
    })
}

/// What the list has and the weights of the elements do not: what is put on when they stand.
fn not_weighed(outside: &BTreeSet<&str>) -> Option<Message> {
    let names = few(&outside
        .iter()
        .map(|own| (*own).to_owned())
        .collect::<Vec<_>>());
    (!outside.is_empty()).then(|| {
        Message::new(
            format!("Here, but not in the weights of the element list, because it lies outside on the elements: {names}."),
            format!("Hier gezählt, aber nicht in den Gewichten der Elementliste, weil es außen auf den Elementen liegt: {names}."),
        )
    })
}

/// What the list was reckoned with, above its headings.
fn head(
    choice: &InsulationChoice,
    sums: &BTreeMap<RowKey, Sum>,
    unrolled: &BTreeSet<String>,
) -> Vec<Message> {
    let mut head = Vec::new();
    let both = |value: f64| {
        let decimals = usize::from((value - value.round()).abs() > 1e-6);
        [Language::English, Language::German].map(|own| number(value, decimals, own))
    };
    if sums.values().any(|sum| sum.roll.is_some()) {
        let [en, de] = both(choice.overlap.unwrap_or(USUAL_OVERLAP));
        head.push(Message::new(
            format!("Membranes in whole lengths over each face, overlap {en} mm. Openings and gaps up to 2 m wide are not saved."),
            format!("Folien in ganzen Bahnen über jede Fläche, Überlappung {de} mm. Öffnungen und Lücken bis 2 m Breite sind nicht abgezogen."),
        ));
    }
    if !unrolled.is_empty() {
        let names = few(&unrolled.iter().cloned().collect::<Vec<_>>());
        head.push(Message::new(
            format!("Only the area, for no usable width of a roll is known (`insulationlist roll=1500`): {names}."),
            format!("Nur die Fläche, weil keine brauchbare Rollenbreite bekannt ist (`dämmliste roll=1500`): {names}."),
        ));
    }
    let has_pieces = sums.values().any(|sum| sum.size.is_some());
    if let Some(oversize) = choice.oversize.filter(|own| *own > 0.0 && has_pieces) {
        let [en, de] = both(oversize);
        head.push(Message::new(
            format!("Pieces are {en} mm larger in width and height than the room between the timbers, loose material excepted. Net quantities are without that."),
            format!("Zuschnitte sind in Breite und Höhe {de} mm größer als das Gefach, außer bei losem Material. Die Nettomengen sind ohne Übermaß."),
        ));
    }
    if let Some(waste) = choice.waste.filter(|own| *own > 0.0) {
        let [en, de] = both(waste);
        head.push(Message::new(
            format!("Waste {en} %, only in the columns that say so."),
            format!("Verschnitt {de} %, nur in den Spalten, die es sagen."),
        ));
    }
    head
}
