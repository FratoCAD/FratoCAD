//! The list of the elements that walls, floors and roofs are built and carried in, in the order in which they are put
//! up: how large and heavy each is, where it hangs in balance, and whether a usual lorry takes it. What an
//! element weighs is worked out in `lifting_points.rs`. Specification: `docs/specs/elements.md`, section 5.

use std::collections::BTreeSet;
use std::sync::Arc;

use frato_command::{Cell, Column, CommandError, Language, Message, Table, Text, number, plural};
use frato_geom::{Aabb, DVec3, Frame, Shape};
use frato_lists::{Filter, ListTable};
use frato_timber::{ElementId, Part};
use serde_json::{Value, json};

use crate::building::{Mark, state_label};
use crate::checks::{guarded, parallel};
use crate::commands::{busy, geometry_error};
use crate::element_numbers::in_order;
use crate::elements::PieceOf;
use crate::geometry::{Evaluated, Geometry};
use crate::lifting_points::{
    Balance, Carriers, Gaps, NoWeight, Piece, Way, assumed, assumed_in_pitch, both,
};
use crate::lists::{ToEnter, groups};
use crate::loads::listed;
use crate::session::Session;
use crate::specs::t;
use crate::wood;

/// By this name `list.export` knows it.
pub(crate) const ELEMENT_LIST: &str = "elements";

/// What a usual flat trailer takes, in millimetres: how long, how wide what lies on it may be, and how high what
/// stands on it. Of the 4.00 m that are allowed on the road 1.20 m are under the load.
const LORRY: [f64; 3] = [13_600.0, 2550.0, 2800.0];

/// How an element is lifted, the loads and pulls, and how far it leans. First the way in which a sling has to pull most.
const OF_WAY: usize = 4;

const COLUMNS: [Column; 20] = [
    column("number", "No.", "Nr.", ""),
    column("element", "Element", "Element", ""),
    column("storey", "Storey", "Geschoss", ""),
    column(
        "length",
        "Length with all layers",
        "Länge mit allen Schichten",
        "mm",
    ),
    column(
        "width",
        "Height or width with all layers",
        "Höhe oder Breite mit allen Schichten",
        "mm",
    ),
    column(
        "thickness",
        "Thickness with all layers",
        "Dicke mit allen Schichten",
        "mm",
    ),
    column("weight", "Weight", "Gewicht", "kg"),
    column("weight_remark", "Weight is", "Gewicht gilt", ""),
    column("lorry", "Usual lorry", "Üblicher Lkw", ""),
    column(
        "centre_from",
        "Centre of gravity from start",
        "Schwerpunkt ab Anfang",
        "mm",
    ),
    column(
        "centre_up",
        "Centre of gravity up or along joists",
        "Schwerpunkt hoch oder längs Balken",
        "mm",
    ),
    column(
        "points",
        "Lifting points from start",
        "Anschlagpunkte ab Anfang",
        "mm",
    ),
    column("way", "How it is lifted", "Wie es gehoben wird", ""),
    column(
        "loads",
        "Vertical load of each point, at most",
        "Senkrechte Last je Punkt, höchstens",
        "kg",
    ),
    column(
        "pulls",
        "Pull in the sling, at most, at 60° to the horizontal or steeper",
        "Zug in der Schlinge, höchstens, bei 60° zur Waagerechten oder steiler",
        "kg",
    ),
    column("tilt", "Out of level", "Schieflage", "°"),
    column(
        "other_way",
        "Other way of lifting",
        "Andere Art zu heben",
        "",
    ),
    column(
        "other_loads",
        "Vertical load the other way",
        "Senkrechte Last bei der anderen Art",
        "kg",
    ),
    column(
        "other_pulls",
        "Pull the other way",
        "Zug bei der anderen Art",
        "kg",
    ),
    column(
        "other_tilt",
        "Out of level the other way",
        "Schieflage bei der anderen Art",
        "°",
    ),
];

/// Only elements of roofs are lifted in more than one way, so only a list with some of them has the columns for it.
fn columns<T>(all: impl IntoIterator<Item = T>, has_ways: bool) -> Vec<T> {
    let first = COLUMNS.len() - 2 * OF_WAY;
    let is_there = |place: usize| has_ways || (place != first && place < first + OF_WAY);
    let all = all.into_iter().enumerate();
    all.filter_map(|(place, own)| is_there(place).then_some(own))
        .collect()
}

/// As in the production list, only in a drawing with marks.
const STATE: Column = column("state", "State", "Bauzustand", "");

const fn column(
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

/// One element as the list has it.
struct Line {
    /// The number of the element, wherever it is shown.
    number: u32,
    /// What it is called: its assembly may have another name than the element.
    name: String,
    parts: BTreeSet<ElementId>,
    storey: String,
    /// What goes is listed, but nobody lifts it.
    mark: Option<Mark>,
    /// Whether it lies on the lorry, and does not stand.
    is_flat: bool,
    /// Or why nobody knows what it weighs.
    balance: Result<Balance, NoWeight>,
    /// The box around it, as [`Session::boxes_of`] gives it.
    around: Aabb,
    /// Length, height or width, and thickness.
    size: DVec3,
    /// From the start of the element or its first edge, and up from its foot or along the joists.
    centre: Option<[f64; 2]>,
    /// The same of each lifting point.
    points: Vec<[f64; 2]>,
}

/// That a sum of weights leaves these elements out. None if it has all of them.
pub(crate) fn without_elements(numbers: &[u32]) -> Option<Message> {
    let count = numbers.len();
    (count > 0).then(|| {
        both(|language| {
            let numbers = listed(numbers, language);
            match language {
                Language::English => format!(
                    "Without the weight of {count} {}, which is not known: No. {numbers}.",
                    plural(count, "element", "elements")
                ),
                Language::German => format!(
                    "Ohne das Gewicht von {count} {}, das nicht bekannt ist: Nr. {numbers}.",
                    plural(count, "Element", "Elementen")
                ),
            }
        })
    })
}

/// What stands beside a sum of weights without those of these elements.
pub(crate) fn at_least(numbers: &[u32], language: Language) -> Option<String> {
    (!numbers.is_empty()).then(|| {
        let numbers = listed(numbers, language);
        match language {
            Language::English => format!("at least, without No. {numbers}"),
            Language::German => format!("mindestens, ohne Nr. {numbers}"),
        }
    })
}

fn whole(value: f64) -> Cell {
    Cell::Number { value, decimals: 0 }
}

/// A size for the crane and the lorry: up to the next whole millimetre, for half of one too few does not fit.
fn rounded_up(size: f64) -> f64 {
    (size - 0.05).ceil()
}

fn text(text: String) -> Cell {
    if text.is_empty() {
        Cell::Empty
    } else {
        Cell::Text(text)
    }
}

impl Line {
    fn is_going(&self) -> bool {
        self.mark == Some(Mark::Demolished)
    }

    /// Size on the platform and the local axis along it. On a flat element
    /// the first size runs along the joists or rafters (local Y).
    fn on_lorry(&self) -> ([f64; 3], DVec3) {
        let DVec3 { x, y, z } = self.size;
        match self.is_flat {
            true if x >= y => ([x, y, z], DVec3::Y),
            true => ([y, x, z], DVec3::X),
            false => ([x, y, z], DVec3::X),
        }
    }

    /// In which way it is too large for a usual lorry.
    fn too_large(&self) -> Option<Text> {
        let [longest, widest, highest] = LORRY;
        let is_beyond = |value: f64, most: f64| value > most + 0.5;
        let ([length, across, _], _) = self.on_lorry();
        if is_beyond(length, longest) {
            Some(t("longer than 13600", "länger als 13600"))
        } else if self.is_flat && is_beyond(across, widest) {
            Some(t("wider than 2550", "breiter als 2550"))
        } else if !self.is_flat && is_beyond(across, highest) {
            Some(t("higher than 2800", "höher als 2800"))
        } else {
            None
        }
    }

    fn cells(&self, language: Language) -> Vec<Cell> {
        let points = self.points.iter().map(|[from, along]| {
            let from = number(*from, 0, language);
            if self.is_flat {
                format!("{from} × {}", number(*along, 0, language))
            } else {
                from
            }
        });
        let balance = self.balance.as_ref().ok();
        let lifted = balance.filter(|_| !self.is_going());
        let mut ways = lifted.into_iter().flat_map(|own| &own.ways);
        let mut of_way = || self.of_way(ways.next(), language);
        let (first, other) = (of_way(), of_way());
        let cells = [
            Cell::Integer(self.number.into()),
            text(self.name.clone()),
            text(self.storey.clone()),
            whole(rounded_up(self.size.x)),
            whole(rounded_up(self.size.y)),
            whole(rounded_up(self.size.z)),
            balance.map_or(Cell::Empty, |own| whole(own.weight(0))),
            text(
                (self.balance.as_ref())
                    .map_or_else(|none| none.why.clone(), Balance::remarks)
                    .get(language)
                    .to_owned(),
            ),
            text(
                self.too_large()
                    .map_or("", |said| said.get(language))
                    .to_owned(),
            ),
            self.centre.map_or(Cell::Empty, |[from, _]| whole(from)),
            self.centre.map_or(Cell::Empty, |[_, up]| whole(up)),
            text(match lifted.and_then(Balance::why_no_points) {
                _ if self.is_going() => String::new(),
                Some(why) => why.get(language).to_owned(),
                None => points.collect::<Vec<_>>().join("; "),
            }),
        ];
        cells.into_iter().chain(first).chain(other).collect()
    }

    /// How it is lifted, the loads and pulls at the points, and how far it leans.
    fn of_way(&self, way: Option<&Way>, language: Language) -> [Cell; OF_WAY] {
        let Some(way) = way else {
            return [const { Cell::Empty }; OF_WAY];
        };
        let points = self.balance.as_ref().map_or(&[][..], |own| &own.points);
        let name = way.name(points);
        let (loads, pulls): (Vec<String>, Vec<String>) = way
            .loads(0)
            .map(|(load, pull)| (number(load, 0, language), number(pull, 0, language)))
            .unzip();
        let why = way.warning().map(|why| why.get(language).to_owned());
        let pulls: Vec<String> = pulls.into_iter().chain(why).collect();
        let tilt = way.tilt().map(|[a, b]| a.max(b));
        [
            name.map_or(Cell::Empty, |name| text(name.get(language).to_owned())),
            text(loads.join("; ")),
            text(pulls.join("; ")),
            tilt.map_or(Cell::Empty, |value| Cell::Number { value, decimals: 1 }),
        ]
    }

    fn value(&self) -> Value {
        let mut value = match &self.balance {
            Ok(balance) => balance.value(),
            Err(none) => {
                json!({ "weight": null, "points": [], "notes": [none.whole().en], "without": none.why.en })
            }
        };
        if let Some(value) = value.as_object_mut() {
            let size = self.size.to_array().map(rounded_up);
            value.insert("number".into(), json!(self.number));
            value.insert("element".into(), json!(self.name));
            value.insert("storey".into(), json!(self.storey));
            value.insert("size".into(), json!(size));
            value.insert("fits_lorry".into(), json!(self.too_large().is_none()));
            if self.is_going() {
                for key in ["ways", "second_start"] {
                    value.remove(key);
                }
                value.insert("points".into(), json!([]));
                value.insert("tilt".into(), Value::Null);
                value.insert("notes".into(), json!([]));
            }
        }
        value
    }
}

/// Kept for selection and the explanation, never passed to the packer.
pub(crate) struct AuxiliaryElement {
    pub number: u32,
    pub name: String,
    pub parts: BTreeSet<ElementId>,
}

/// An element as a lorry carries it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Cargo {
    pub key: String,
    pub number: u32,
    pub name: String,
    pub parts: BTreeSet<ElementId>,
    /// In kg. Or why nobody knows it.
    pub weight: Result<f64, NoWeight>,
    /// What the weight leaves out.
    pub gaps: Gaps,
    /// Along the platform, the height or the width, and the thickness, with all layers.
    pub size: [f64; 3],
    /// Its centre of gravity from the end that is at the headboard.
    pub centre: f64,
    /// Floors and roofs lie, walls stand.
    pub lies: bool,
}

/// The box around the blank of a sheet that `frame` places. None for anything else.
fn outline_box(part: &Part, frame: &Frame) -> Option<Aabb> {
    let Shape::Prism {
        frame: own,
        region,
        height,
    } = &part.blank
    else {
        return None;
    };
    let whole = frame.compose(own).ok()?;
    let corners = region.outer().iter();
    let corners =
        corners.flat_map(|corner| [0.0, *height].map(|up| whole.point_to_world(corner.extend(up))));
    Aabb::around(corners)
}

/// The box around an element as far as it is known without the kernel, and what may make it larger: a guess at its box,
/// its solid and its place.
struct Outline {
    around: Aabb,
    perhaps: Vec<(Option<Aabb>, Arc<Evaluated>, Frame)>,
}

impl Outline {
    /// Asks the kernel, and only for what may make the box larger.
    fn measured(&self, geometry: &dyn Geometry) -> Result<Aabb, Message> {
        let mut around = self.around;
        for (own, done, frame) in &self.perhaps {
            let is_inside = own.is_some_and(|own| {
                own.min.cmpge(around.min).all() && own.max.cmple(around.max).all()
            });
            if !is_inside {
                around = around.union(&guarded(|| geometry.bounds(&done.solid, frame))?);
            }
        }
        Ok(around)
    }
}

impl Session {
    /// What is known without the kernel of the box around the parts of an element: along the wall or across the joists,
    /// the other level way, and up, all from its start.
    fn outline_of(
        &self,
        (_, element): Piece<'_>,
        parts: &BTreeSet<ElementId>,
    ) -> Result<Outline, CommandError> {
        let place = element.hang.frame().map_err(geometry_error)?;
        let model = &self.history.state().model;
        let mut around = Aabb {
            min: DVec3::MAX,
            max: DVec3::MIN,
        };
        let plan = self.with_engine(|engine| engine.plan().cloned());
        let plan = plan.flatten().ok_or_else(busy)?;
        let mut perhaps = Vec::new();
        for (id, _, done) in self.solids(parts)? {
            let (Some(part), Some(planned)) = (model.element(id), plan.part(id)) else {
                continue;
            };
            if !done.is_solid() {
                let own = wood::bounds(&planned.part, &part.frame, &place).ok_or_else(busy)?;
                around = around.union(&own);
                continue;
            }
            let frame = place.relative(&part.frame).map_err(geometry_error)?;
            let carved = self.with_engine(|engine| engine.carved(planned)).flatten();
            let (own, is_all) = match &carved {
                Some(carved) => {
                    let (corners, is_all) = carved.corners();
                    let corners = corners.map(|corner| frame.point_to_world(corner));
                    (Aabb::around(corners), is_all)
                }
                None => (
                    outline_box(&planned.part, &frame),
                    planned.part.cuts.is_empty(),
                ),
            };
            match own {
                Some(own) if is_all => around = around.union(&own),
                own => perhaps.push((own, done, frame)),
            }
        }
        Ok(Outline { around, perhaps })
    }

    /// The boxes around these elements, which are weighed already: along the wall or across the joists, the other level
    /// way, and up, all from the start of the element.
    fn boxes_of(
        &self,
        pieces: &[(Piece<'_>, BTreeSet<ElementId>)],
    ) -> Result<Vec<Aabb>, CommandError> {
        let geometry = self.with_engine(|engine| Arc::clone(engine.geometry()));
        let geometry = geometry.ok_or_else(busy)?;
        let known = pieces.iter().map(|(piece, parts)| {
            let around = self.kept_box(piece.1);
            around.map_or_else(
                || self.outline_of(*piece, parts),
                |around| {
                    let perhaps = Vec::new();
                    Ok(Outline { around, perhaps })
                },
            )
        });
        let known = known.collect::<Result<Vec<Outline>, _>>()?;
        let found = parallel(known.len(), |at| {
            let own = known.get(at)?;
            Some(own.measured(geometry.as_ref()))
        });
        let found = found.into_iter().flatten();
        let boxes = found.collect::<Result<Vec<Aabb>, _>>();
        let boxes = boxes.map_err(CommandError::Refused)?;
        for ((piece, _), around) in pieces.iter().zip(&boxes) {
            self.keep_box(piece.1, *around);
        }
        Ok(boxes)
    }

    /// What the list says of these elements. The kernel is asked for several of them at a time.
    fn lines_of(
        &self,
        carriers: &Carriers,
        pieces: Vec<(Piece<'_>, BTreeSet<ElementId>)>,
    ) -> Result<Vec<Line>, CommandError> {
        self.measure_ahead(pieces.iter().map(|(piece, parts)| (*piece, parts)));
        let balances = pieces
            .iter()
            .map(|(piece, parts)| self.weighed_from(*piece, carriers, parts));
        let balances = balances.collect::<Result<Vec<_>, _>>()?;
        let boxes = self.boxes_of(&pieces)?;
        let lines = pieces.into_iter().zip(balances).zip(boxes);
        let lines = lines
            .map(|(((piece, parts), balance), around)| self.line_of(piece, parts, balance, around));
        Ok(lines.collect())
    }

    fn line_of(
        &self,
        (home, element): Piece<'_>,
        parts: BTreeSet<ElementId>,
        balance: Result<Balance, NoWeight>,
        around: Aabb,
    ) -> Line {
        let is_flat = !matches!(element.of, PieceOf::Wall(_));
        let size = around.max - around.min;
        let storeys = home.recipe.storeys();
        let storey = storeys.get(&element.of.number()).copied();
        let doc = self.history.state();
        let numbers = &doc.element_numbers;
        Line {
            number: numbers.get(&element.key).unwrap_or_default(),
            name: element.name.clone(),
            parts,
            storey: storey.unwrap_or_default().to_owned(),
            mark: doc.building.of(&home.recipe, element.of.number()),
            is_flat,
            around,
            size: if is_flat {
                DVec3::new(size.y, size.x, size.z)
            } else {
                DVec3::new(size.x, size.z, size.y)
            },
            centre: (balance.as_ref().ok()).map(|own| own.distances(own.centre)),
            points: (balance.iter())
                .flat_map(|own| own.points.iter().map(|point| own.distances(*point)))
                .collect(),
            balance,
        }
    }

    /// Every element that can be carried, in the order of the list.
    pub(crate) fn cargo(&self) -> Result<Vec<Cargo>, CommandError> {
        self.cargo_and_skipped().map(|(cargo, _)| cargo)
    }

    pub(crate) fn cargo_and_skipped(
        &self,
    ) -> Result<(Vec<Cargo>, Vec<AuxiliaryElement>), CommandError> {
        self.wait_for_solids()?;
        let mut pieces: Vec<Piece<'_>> = self.pieces().collect();
        pieces.sort_by(|(_, a), (_, b)| in_order(a, b));
        self.forget_weights();
        let names = self.element_names();
        let carriers = self.history.state().carriers();
        let left = self.history.state().purchases().0;
        let mut skipped = Vec::new();
        let mut with_parts = Vec::new();
        for piece in pieces {
            let mut parts = carriers.parts(piece);
            if carriers.stays.contains(&piece.1.key) {
                continue;
            }
            parts.retain(|id| !left.contains(id));
            if parts.is_empty() {
                let (home, element) = piece;
                let numbers = &self.history.state().element_numbers;
                skipped.push(AuxiliaryElement {
                    number: numbers.get(&element.key).unwrap_or_default(),
                    name: names.get(&element.key).unwrap_or(&element.name).clone(),
                    parts: element
                        .parts
                        .iter()
                        .filter_map(|key| home.part(key))
                        .collect(),
                });
            } else {
                with_parts.push((piece, parts));
            }
        }
        let pieces: Vec<_> = with_parts.iter().map(|(piece, _)| *piece).collect();
        let lines = self.lines_of(&carriers, with_parts)?;
        let cargo = pieces.iter().zip(lines).map(|(piece, line)| {
            let element = piece.1;
            let place = element.hang.frame().map_err(geometry_error)?;
            let centre = line.balance.as_ref().ok();
            let centre = centre.map(|own| place.point_to_local(own.centre) - line.around.min);
            let centre = centre.unwrap_or((line.around.max - line.around.min) / 2.0);
            let (size, along) = line.on_lorry();
            let centre = centre.dot(along);
            Ok(Cargo {
                key: element.key.clone(),
                number: line.number,
                name: names.get(&element.key).unwrap_or(&line.name).clone(),
                gaps: Gaps {
                    loose: carriers.loose(*piece, self),
                    ..line.balance.as_ref().map(Balance::gaps).unwrap_or_default()
                },
                weight: line.balance.map(|own| own.weight(0)),
                parts: line.parts,
                size,
                centre,
                lies: line.is_flat,
            })
        });
        Ok((cargo.collect::<Result<_, CommandError>>()?, skipped))
    }

    /// The list, the same as data, and what is to be said of it. Everything that stands lower comes first, and what is taken apart in its own
    /// order.
    pub(crate) fn element_table(
        &self,
        only: Option<&BTreeSet<ElementId>>,
        group: Option<&str>,
        language: Language,
    ) -> Result<(ListTable, Vec<Value>, Vec<Message>), CommandError> {
        self.wait_for_solids()?;
        let filter = Filter {
            groups: groups(group),
            ..Filter::default()
        };
        let (items, _) = self.list_items(only, language)?;
        let items = items.iter().filter(|item| filter.takes(item));
        let meant: BTreeSet<ElementId> = items.map(|item| ElementId(item.part.id)).collect();
        let doc = self.history.state();
        let mut source = std::borrow::Cow::Borrowed(doc);
        if !doc.building.is_empty() {
            source.to_mut().building = Default::default();
        }
        let mut pieces: Vec<Piece<'_>> = source.pieces().collect();
        pieces.sort_by(|(_, a), (_, b)| in_order(a, b));
        self.forget_weights();
        let names = self.element_names();
        // What goes is weighed with all that is in it, what stays only with what stays.
        let is_marked = !doc.building.is_empty();
        let going = source.carriers();
        let staying = is_marked.then(|| doc.carriers());
        let staying = staying.as_ref().unwrap_or(&going);
        let is_going = |(home, own): Piece<'_>| {
            let number = own.of.number();
            doc.building.demolished(&home.recipe, number)
        };
        let with_parts = pieces.into_iter().map(|piece| {
            let carriers = if is_going(piece) { &going } else { staying };
            (piece, carriers.parts(piece))
        });
        let with_parts = with_parts.filter(|(_, parts)| !parts.is_disjoint(&meant));
        let with_parts: Vec<_> = with_parts.collect();
        let ids = with_parts
            .iter()
            .flat_map(|(_, p)| p.iter().copied())
            .collect::<BTreeSet<_>>();
        let note = doc.output("all", ids).1;
        let (gone, kept) = with_parts
            .into_iter()
            .partition::<Vec<_>, _>(|(piece, _)| is_going(*piece));
        let mut seen = doc.part_marks().into_keys().collect();
        let mut lines = Vec::new();
        for (carriers, own) in [(staying, kept), (&going, gone)] {
            let selected: Vec<_> = own.iter().map(|(piece, _)| *piece).collect();
            for (mut line, piece) in self.lines_of(carriers, own)?.into_iter().zip(selected) {
                carriers
                    .loose(piece, self)
                    .report(&mut line.balance, &mut seen);
                if let Some(name) = names.get(&piece.1.key) {
                    line.name.clone_from(name);
                }
                lines.push((piece.1, line));
            }
        }
        lines.sort_by(|(a, _), (b, _)| in_order(a, b));
        let lines: Vec<Line> = lines.into_iter().map(|(_, line)| line).collect();
        let lifted = || lines.iter().filter(|line| !line.is_going());
        let balances = || lifted().filter_map(|line| line.balance.as_ref().ok());
        let has_ways = balances().any(|own| own.ways.len() > 1);
        let mut totals = columns(vec![Cell::Empty; COLUMNS.len()], has_ways);
        // A note says which elements are not in it.
        let weight = balances().map(|own| own.weight(0));
        let weight = weight.reduce(|sum, own| sum + own);
        let unweighed = lifted().filter(|line| line.balance.is_err());
        let unweighed: Vec<u32> = unweighed.map(|line| line.number).collect();
        let least = weight.and_then(|_| at_least(&unweighed, language));
        let sums = [
            (1, text(format!("Σ {}", lifted().count()))),
            (6, weight.map_or(Cell::Empty, whole)),
            (7, text(least.unwrap_or_default())),
        ];
        for (place, sum) in sums {
            if let Some(slot) = totals.get_mut(place) {
                *slot = sum;
            }
        }
        let rows = lines.iter();
        let mut table = Table {
            columns: columns(COLUMNS, has_ways),
            rows: rows
                .map(|line| columns(line.cells(language), has_ways))
                .collect(),
            totals: if lines.is_empty() { Vec::new() } else { totals },
        };
        if is_marked {
            table.columns.push(STATE);
            for (row, line) in table.rows.iter_mut().zip(&lines) {
                row.push(text(state_label(line.mark).get(language).to_owned()));
            }
            if !lines.is_empty() {
                table.totals.push(Cell::Empty);
            }
        }
        let mut table = ListTable::from(&table);
        table.title = Message::new("Elements", "Elemente");
        // Whoever has only the list in hand has to know what the loads and pulls hold for.
        let mut ways = balances().flat_map(|own| &own.ways);
        if ways.any(|way| way.loads(0).next().is_some()) {
            table.notes.push(assumed());
        }
        if has_ways {
            table.notes.push(assumed_in_pitch());
        }
        let mut enter = ToEnter::default();
        for none in lifted().filter_map(|line| line.balance.as_ref().err()) {
            none.enter.iter().for_each(|own| enter.add(own));
        }
        let lacks = without_elements(&unweighed).map(|lacks| {
            if enter == ToEnter::default() {
                return lacks;
            }
            let [en, de] = enter.how();
            Message::new(lacks.en + &en, lacks.de + &de).going_on(enter.next())
        });
        let left = lines.iter().any(Line::is_going).then(|| {
            Message::new(
                "Demolished elements are not in the total and have no lifting points.",
                "Abbruch zählt nicht in der Summe und hat keine Anschlagpunkte.",
            )
        });
        let said: Vec<Message> = lacks.into_iter().chain(note).chain(left).collect();
        table.notes.extend(said.iter().cloned());
        for (row, line) in table.rows.iter_mut().zip(&lines) {
            row.elements = line.parts.iter().map(|id| id.0).collect();
        }
        let values = lines.iter().map(Line::value);
        Ok((table, values.collect(), said))
    }
}
