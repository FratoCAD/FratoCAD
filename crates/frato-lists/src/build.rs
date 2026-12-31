//! Builds a [`ListTable`] from parts and a layout.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{Cell, Language, Message};
use frato_materials::{Materials, Unit as PriceUnit};

use crate::error::{ListError, Result};
use crate::layout::{
    ColumnField, ColumnSpec, FieldKind, Filter, ListLayout, SectionKind, Unit, column_keys,
};
use crate::list::MissingVolume;
use crate::numbering::Numbering;
use crate::oversize::{OversizeRules, glob, list_dims, written};
use crate::part::{PartInput, Section};
use crate::table::{Align, ListTable, RowKind, TableColumn, TableRow};

/// One element as the list sees it: the part plus what only the model knows.
#[derive(Debug, Clone, PartialEq)]
pub struct ListItem {
    pub part: PartInput,
    /// Role of the element, for the filter and the role column.
    pub role: String,
    /// The name of the storey it is in.
    pub storey: String,
    /// The number and the name of the element of a wall, a floor or a roof that it is built into.
    pub element: Option<(u32, String)>,
    /// The number and the name of the assembly it is in.
    pub assembly: String,
    /// The colour that was given to it, in words.
    pub colour: String,
    /// User attributes by key.
    pub attributes: BTreeMap<String, String>,
    /// Exact surface of the element in mm2, if the caller has it.
    pub surface: Option<f64>,
    /// Uncut steel section in square millimetres, not the box around the profile.
    pub profile_area: Option<f64>,
    /// How many pieces the element stands for (at least 1).
    pub quantity: u32,
    /// Only of a panel that is a board by the metre: the width of the board it is sawn from. The length of the part is
    /// then along the board, and its width the one that is left of it.
    pub board: Option<f64>,
}

impl ListItem {
    pub fn new(part: PartInput) -> Self {
        Self {
            part,
            role: String::new(),
            storey: String::new(),
            element: None,
            assembly: String::new(),
            colour: String::new(),
            attributes: BTreeMap::new(),
            surface: None,
            profile_area: None,
            quantity: 1,
            board: None,
        }
    }

    /// The section to buy: a narrower board is sawn from one as wide as the others.
    pub(crate) fn bought_section(&self) -> Section {
        match (self.part.section, self.board) {
            (Section::Panel { thickness, .. }, Some(width)) => Section::Panel { thickness, width },
            (section, _) => section,
        }
    }

    /// Whether it is bought in lengths: timbers and boards by the metre.
    pub fn is_bar(&self) -> bool {
        self.board.is_some() || !matches!(self.part.section, Section::Panel { .. })
    }
}

/// What the list needs besides the parts and the layout.
#[derive(Debug, Clone, Copy)]
pub struct ListContext<'a> {
    /// Numbers to show; without, the number the part carries.
    pub numbering: Option<&'a Numbering>,
    /// What the materials weigh; a part of a name that is not in it has no weight.
    pub materials: &'a Materials,
    pub oversize: &'a OversizeRules,
    pub missing_volume: MissingVolume,
    /// The keys of the user attributes that hold numbers. They are numbers in the list too, with the decimals
    /// that were typed.
    pub numbers: &'a BTreeSet<String>,
    /// For the words in the cells.
    pub language: Language,
}

/// The list and what was missing while building it.
#[derive(Debug, Clone, PartialEq)]
pub struct BuiltList {
    /// Quantities of the sorted data rows, even when the layout hides the count.
    pub quantities: Vec<usize>,
    /// Input IDs deliberately excluded by this layout.
    pub filtered: Vec<u64>,
    pub table: ListTable,
    /// Parts without an exact net volume.
    pub missing_volume: Vec<u64>,
    /// What the weights leave out.
    pub unweighed: Unweighed,
}

/// The parts of a list whose weight nobody knows. Their cells are empty, and no sum has them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unweighed {
    /// How many, counting each piece of a quantity.
    pub parts: u32,
    /// How many of them have no material.
    pub without_material: u32,
    /// Which these are.
    pub unnamed: BTreeSet<u64>,
    /// The materials of the others: names that the table does not know.
    pub materials: BTreeSet<String>,
}

impl Unweighed {
    /// Counts those of another list too.
    pub fn add(&mut self, other: Self) {
        self.parts = self.parts.saturating_add(other.parts);
        self.without_material = (self.without_material).saturating_add(other.without_material);
        self.unnamed.extend(other.unnamed);
        self.materials.extend(other.materials);
    }

    /// Counts the part, `count` times, if the table does not know what its material weighs.
    pub fn look_at(&mut self, materials: &Materials, id: u64, material: &str, count: u32) {
        if materials.weigh(material).is_some() {
            return;
        }
        self.parts = self.parts.saturating_add(count);
        match material.trim() {
            "" => {
                self.without_material = self.without_material.saturating_add(count);
                self.unnamed.insert(id);
            }
            name => {
                self.materials.insert(name.to_owned());
            }
        }
    }
}

const MAX_ITEMS: usize = 200_000;

#[derive(Debug, Clone)]
struct Row {
    elements: Vec<u64>,
    number: Option<u32>,
    /// Which of the groups of equal parts it is in.
    class: Option<usize>,
    name: String,
    group: String,
    subgroup: String,
    storey: String,
    element: Option<(u32, String)>,
    assembly: String,
    colour: String,
    material: String,
    role: String,
    comment: String,
    attributes: BTreeMap<String, String>,
    count: i64,
    width: Option<f64>,
    height: Option<f64>,
    length: f64,
    order_width: Option<f64>,
    order_height: Option<f64>,
    order_length: f64,
    volume_each: f64,
    weight_each: Option<f64>,
    volume: f64,
    order_volume: f64,
    weight: Option<f64>,
    /// By the net measures, and by the ordered ones; `None` if the material has no price.
    price: Option<f64>,
    order_price: Option<f64>,
    /// Pieces without a price.
    unpriced: i64,
    /// Pieces without a weight.
    unweighed: i64,
    surface: Option<f64>,
    board_area: Option<f64>,
    /// The same with the size that is bought.
    order_area: Option<f64>,
    running: Option<f64>,
    order_running: Option<f64>,
}

fn add(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x + y),
        (x, None) | (None, x) => x,
    }
}

impl Row {
    fn merge(&mut self, other: &Row) {
        self.elements.extend(&other.elements);
        self.count += other.count;
        self.volume += other.volume;
        self.order_volume += other.order_volume;
        self.weight = add(self.weight, other.weight);
        self.price = add(self.price, other.price);
        self.order_price = add(self.order_price, other.order_price);
        self.unpriced += other.unpriced;
        self.unweighed += other.unweighed;
        self.surface = add(self.surface, other.surface);
        self.board_area = add(self.board_area, other.board_area);
        self.order_area = add(self.order_area, other.order_area);
        self.running = add(self.running, other.running);
        self.order_running = add(self.order_running, other.order_running);
    }
}

enum Val {
    Empty,
    Text(String),
    Int(i64),
    Num(f64),
}

fn text_val(s: &str) -> Val {
    if s.is_empty() {
        Val::Empty
    } else {
        Val::Text(s.to_owned())
    }
}

fn opt(v: Option<f64>) -> Val {
    v.map_or(Val::Empty, Val::Num)
}

/// Base units: mm, mm2, mm3, kg.
fn value(field: &ColumnField, row: &Row, totals: &HashMap<String, f64>) -> Val {
    match field {
        ColumnField::Number => row.number.map_or(Val::Empty, |n| Val::Int(i64::from(n))),
        ColumnField::Name => text_val(&row.name),
        ColumnField::Group => text_val(&row.group),
        ColumnField::Subgroup => text_val(&row.subgroup),
        ColumnField::Storey => text_val(&row.storey),
        ColumnField::ElementNumber => {
            let number = row.element.as_ref().map(|(number, _)| *number);
            number.map_or(Val::Empty, |n| Val::Int(i64::from(n)))
        }
        ColumnField::Element => {
            let name = row.element.as_ref().map(|(_, name)| name);
            name.map_or(Val::Empty, |name| text_val(name))
        }
        ColumnField::Assembly => text_val(&row.assembly),
        ColumnField::Material => text_val(&row.material),
        ColumnField::Colour => text_val(&row.colour),
        ColumnField::Role => text_val(&row.role),
        ColumnField::Comment => text_val(&row.comment),
        ColumnField::Attribute(key) => row.attributes.get(key).map_or(Val::Empty, |v| text_val(v)),
        ColumnField::Unknown(_) => Val::Empty,
        ColumnField::Count => Val::Int(row.count),
        ColumnField::Width => opt(row.width),
        ColumnField::Height => opt(row.height),
        ColumnField::Length => Val::Num(row.length),
        ColumnField::OrderWidth => opt(row.order_width),
        ColumnField::OrderHeight => opt(row.order_height),
        ColumnField::OrderLength => Val::Num(row.order_length),
        ColumnField::Allowance => Val::Num(row.order_length - row.length),
        ColumnField::Volume => Val::Num(row.volume),
        ColumnField::VolumeEach => Val::Num(row.volume_each),
        ColumnField::OrderVolume => Val::Num(row.order_volume),
        ColumnField::Weight => opt(row.weight),
        ColumnField::WeightEach => opt(row.weight_each),
        ColumnField::Price => opt(row.price),
        ColumnField::OrderPrice => opt(row.order_price),
        ColumnField::Unpriced => Val::Int(row.unpriced),
        // Beside a weight that has everything there stands nothing.
        ColumnField::Unweighed if row.unweighed == 0 => Val::Empty,
        ColumnField::Unweighed => Val::Int(row.unweighed),
        ColumnField::Surface => opt(row.surface),
        ColumnField::BoardArea => opt(row.board_area),
        ColumnField::RunningMetres => opt(row.running),
        ColumnField::OrderRunningMetres => opt(row.order_running),
        ColumnField::Formula(formula) => opt(formula.result(&|field| {
            let value = match value(field, row, totals) {
                Val::Text(text) => match typed_number(&text) {
                    Some(Cell::Number { value, .. }) => Some(value),
                    _ => None,
                },
                value => number_of(&value),
            };
            Some(value? * field.default_unit().map_or(1.0, Unit::factor))
        })),
        ColumnField::Share(inner) => {
            let total = totals.get(&inner.key()).copied().unwrap_or(0.0);
            match value(inner, row, totals) {
                Val::Num(v) if total > 0.0 => Val::Num(v / total * 100.0),
                Val::Int(v) if total > 0.0 => Val::Num(v as f64 / total * 100.0),
                _ => Val::Empty,
            }
        }
    }
}

fn number_of(v: &Val) -> Option<f64> {
    match v {
        Val::Num(x) => Some(*x),
        Val::Int(x) => Some(*x as f64),
        _ => None,
    }
}

/// The order of names as people count: `Wand 2` before `Wand 10`, and capitals make no difference.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    fn digits(it: &mut std::iter::Peekable<std::vec::IntoIter<char>>) -> String {
        let mut out = String::new();
        while let Some(c) = it.next_if(char::is_ascii_digit) {
            out.push(c);
        }
        out
    }
    let mut a = a
        .to_lowercase()
        .chars()
        .collect::<Vec<_>>()
        .into_iter()
        .peekable();
    let mut b = b
        .to_lowercase()
        .chars()
        .collect::<Vec<_>>()
        .into_iter()
        .peekable();
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let (da, db) = (digits(&mut a), digits(&mut b));
                let (ta, tb) = (da.trim_start_matches('0'), db.trim_start_matches('0'));
                let order = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                a.next();
                b.next();
            }
        }
    }
}

/// Empty values go last, whatever the direction.
fn compare(a: &Val, b: &Val, descending: bool) -> Ordering {
    let order = match (a, b) {
        (Val::Empty, Val::Empty) => return Ordering::Equal,
        (Val::Empty, _) => return Ordering::Greater,
        (_, Val::Empty) => return Ordering::Less,
        (Val::Text(x), Val::Text(y)) => natural_cmp(x, y),
        (Val::Text(_), _) => Ordering::Greater,
        (_, Val::Text(_)) => Ordering::Less,
        (x, y) => number_of(x)
            .unwrap_or(0.0)
            .total_cmp(&number_of(y).unwrap_or(0.0)),
    };
    if descending { order.reverse() } else { order }
}

impl Filter {
    pub fn takes_group(&self, group: &str) -> bool {
        self.groups.is_empty() || self.groups.iter().any(|pattern| glob(pattern, group))
    }

    pub fn takes(&self, item: &ListItem) -> bool {
        let kind = match item.part.section {
            Section::Rect { .. } => SectionKind::Rect,
            Section::Round { .. } => SectionKind::Round,
            Section::Panel { .. } => SectionKind::Panel,
        };
        self.takes_fields(
            &item.part.name,
            &item.part.group,
            &item.part.material,
            &item.role,
            kind,
        )
    }

    /// The same filter for parts which have no production row.
    pub fn takes_fields(
        &self,
        name: &str,
        group: &str,
        material: &str,
        role: &str,
        kind: SectionKind,
    ) -> bool {
        let any = |patterns: &[String], text: &str| {
            patterns.is_empty() || patterns.iter().any(|p| glob(p, text))
        };
        any(&self.names, name)
            && self.takes_group(group)
            && any(&self.materials, material)
            && any(&self.roles, role)
            && (self.sections.is_empty() || self.sections.contains(&kind))
    }
}

/// A body may be a sawn timber or a rolled section. A file need not say which.
#[derive(Default)]
struct BodyOrders {
    measured: Vec<u64>,
    stock_unknown: Vec<u64>,
    priced: bool,
    net: f64,
    incomplete: bool,
}

impl BodyOrders {
    fn notes(self) -> Vec<Message> {
        let mut notes = Vec::new();
        let named = |ids: &[u64]| {
            let mut names: Vec<_> = ids.iter().take(5).map(|id| format!("#{id}")).collect();
            if ids.len() > names.len() {
                names.push(format!("+{}", ids.len() - names.len()));
            }
            names.join(", ")
        };
        if !self.measured.is_empty() {
            let parts = named(&self.measured);
            notes.push(Message::new(
                format!("{parts}: For imported metal without a profile the order uses the solid volume. Check the stock section before ordering."),
                format!("{parts}: Bei eingelesenem Metall ohne Profil zählt das Volumen des Körpers. Vor der Bestellung den Querschnitt des Rohlings prüfen."),
            ));
        }
        if !self.stock_unknown.is_empty() {
            let parts = named(&self.stock_unknown);
            let mut note = Message::new(
                format!(
                    "{parts}: The stock section is unknown. The order uses the surrounding blank. Check the profile and material."
                ),
                format!(
                    "{parts}: Der Querschnitt ist unbekannt. Die Bestellung rechnet mit dem umgebenden Rohling. Profil und Material prüfen."
                ),
            );
            if self.priced {
                note.en.push_str(" The order price may be too high.");
                note.de.push_str(" Der Bestellpreis kann zu hoch sein.");
            }
            if !self.incomplete {
                let net = format!("{:.6}", self.net * 1e-9);
                note.en
                    .push_str(&format!(" Net volume of these parts: {net} m³."));
                note.de.push_str(&format!(
                    " Nettovolumen dieser Teile: {} m³.",
                    net.replace('.', ",")
                ));
            }
            notes.push(note);
        }
        notes
    }
}

fn make_row(
    item: &ListItem,
    ctx: &ListContext<'_>,
    numbering: Option<u32>,
    bodies: &mut BodyOrders,
) -> (Row, bool) {
    let part = &item.part;
    let count = i64::from(item.quantity.max(1));
    let n = count as f64;
    let (volume_each, missing) = match (part.net_volume, ctx.missing_volume) {
        (Some(v), _) => (v, false),
        (None, MissingVolume::Gross) => (part.gross_volume(), true),
        (None, MissingVolume::Empty) => (0.0, true),
    };
    let density = ctx.materials.weigh(&part.material);
    let weight_each = density.map(|density| density * volume_each * 1e-9);
    let (width, height) = list_dims(part.section);
    let bought = item.bought_section();
    let order = ctx.oversize.order_size_from(part, bought);
    // Do not treat net volume as the stock for a timber, a cut part or a larger order.
    let material_price = ctx.materials.price(&part.material);
    let mut measured = None;
    if item.profile_area.is_none()
        && let frato_geom::Shape::Body { brep, .. } = &part.blank
    {
        let metal = ctx.materials.look(&part.material).filling == frato_materials::Filling::Metal;
        if metal
            && brep.is_closed()
            && part.cuts.is_empty()
            && order.length == part.length
            && (order.width, order.height) == list_dims(bought)
        {
            measured = part.net_volume;
        }
        // A timber is bought by its blank. A price by length or count does not use volume.
        if material_price.is_none_or(|price| price.unit == PriceUnit::CubicMetre) {
            if measured.is_some() {
                bodies.measured.push(part.id);
            } else if (metal || ctx.materials.find(&part.material).is_none())
                && matches!(bought, Section::Rect { .. })
                && (missing || volume_each + 1e-6 < part.gross_volume())
            {
                bodies.stock_unknown.push(part.id);
                bodies.priced |= material_price.is_some();
                bodies.incomplete |= missing || !brep.is_closed();
                bodies.net += volume_each * n;
            }
        }
    }
    let order = order.on_its_side(bought);
    let order_volume_each = measured.unwrap_or_else(|| match (item.profile_area, part.section) {
        (Some(area), _) => area * order.length,
        (None, Section::Rect { .. } | Section::Panel { .. }) => {
            order.width.unwrap_or(0.0) * order.height.unwrap_or(0.0) * order.length
        }
        (None, Section::Round { .. }) => {
            let d = order.width.unwrap_or(0.0);
            std::f64::consts::FRAC_PI_4 * d * d * order.length
        }
    });
    let panel = matches!(part.section, Section::Panel { .. });
    let board_area = match part.section {
        Section::Panel { width, .. } => Some(width * part.length),
        _ => None,
    };
    // The ordered rectangle includes allowances and, for ripped boards, the full bought width.
    let order_area = order
        .width
        .filter(|_| panel)
        .map(|width| width * order.length);
    let (price, order_price) = prices(
        material_price,
        &Measures {
            volume: volume_each,
            order_volume: order_volume_each,
            area: board_area,
            order_area,
            length: (!panel).then_some(part.length),
            order_length: (!panel).then_some(order.length),
        },
        n,
    );
    let row = Row {
        elements: vec![part.id],
        number: numbering.or(part.part_number),
        class: None,
        name: part.name.clone(),
        group: part.group.clone(),
        subgroup: part.subgroup.clone(),
        storey: item.storey.clone(),
        element: item.element.clone(),
        assembly: item.assembly.clone(),
        colour: item.colour.clone(),
        material: part.stuff(),
        role: item.role.clone(),
        comment: part.comment.clone(),
        attributes: item.attributes.clone(),
        count,
        width,
        height,
        length: part.length,
        order_width: order.width,
        order_height: order.height,
        order_length: order.length,
        volume_each,
        weight_each,
        volume: volume_each * n,
        order_volume: order_volume_each * n,
        weight: weight_each.map(|w| w * n),
        price,
        order_price,
        unpriced: if price.is_some() { 0 } else { count },
        unweighed: if weight_each.is_some() { 0 } else { count },
        surface: item.surface.map(|s| s * n),
        board_area: board_area.map(|area| area * n),
        order_area: order_area.map(|area| area * n),
        running: item.is_bar().then_some(part.length * n),
        order_running: item.is_bar().then_some(order.length * n),
    };
    (row, missing)
}

/// What one piece measures, in mm, mm2 and mm3.
struct Measures {
    volume: f64,
    order_volume: f64,
    area: Option<f64>,
    order_area: Option<f64>,
    length: Option<f64>,
    order_length: Option<f64>,
}

/// What `n` pieces cost, by the net and by the ordered measures. A price of a kind of measure that the
/// part has none of (a price per square metre of a beam that has no surface) is no price.
fn prices(
    price: Option<frato_materials::Price>,
    one: &Measures,
    n: f64,
) -> (Option<f64>, Option<f64>) {
    let Some(price) = price else {
        return (None, None);
    };
    let by = |amount: Option<f64>| amount.map(|amount| amount * price.amount * n);
    match price.unit {
        PriceUnit::CubicMetre => (
            by(Some(one.volume * 1e-9)),
            by(Some(one.order_volume * 1e-9)),
        ),
        PriceUnit::SquareMetre => {
            let of = |area: Option<f64>| by(area.map(|area| area * 1e-6));
            (of(one.area), of(one.order_area))
        }
        PriceUnit::Metre => (
            by(one.length.map(|length| length * 1e-3)),
            by(one.order_length.map(|length| length * 1e-3)),
        ),
        PriceUnit::Piece => (by(Some(1.0)), by(Some(1.0))),
    }
}

fn label(spec: &ColumnSpec) -> Message {
    let (en, de) = default_label(&spec.field);
    Message::new(
        spec.label_en.clone().unwrap_or(en),
        spec.label_de.clone().unwrap_or(de),
    )
}

/// The heading of a field that got none of its own.
pub fn field_label(field: &ColumnField) -> Message {
    let (en, de) = default_label(field);
    Message::new(en, de)
}

fn default_label(field: &ColumnField) -> (String, String) {
    let pair = |en: &str, de: &str| (en.to_owned(), de.to_owned());
    match field {
        ColumnField::Number => pair("No.", "Nr."),
        ColumnField::Name => pair("Name", "Name"),
        ColumnField::Group => pair("Group", "Gruppe"),
        ColumnField::Subgroup => pair("Subgroup", "Untergruppe"),
        ColumnField::Storey => pair("Storey", "Geschoss"),
        ColumnField::ElementNumber => pair("Element no.", "Elementnr."),
        ColumnField::Element => pair("Element", "Element"),
        ColumnField::Assembly => pair("Assembly", "Baugruppe"),
        ColumnField::Material => pair("Material", "Material"),
        ColumnField::Colour => pair("Colour", "Farbe"),
        ColumnField::Role => pair("Role", "Rolle"),
        ColumnField::Count => pair("Qty", "Anzahl"),
        ColumnField::Width => pair("Width", "Breite"),
        ColumnField::Height => pair("Height", "Höhe"),
        ColumnField::Length => pair("Length", "Länge"),
        ColumnField::OrderWidth => pair("Order width", "Bestellbreite"),
        ColumnField::OrderHeight => pair("Order height", "Bestellhöhe"),
        ColumnField::OrderLength => pair("Order length", "Bestelllänge"),
        ColumnField::Allowance => pair("Allowance", "Zugabe"),
        ColumnField::Volume => pair("Volume", "Volumen"),
        ColumnField::VolumeEach => pair("Volume each", "Volumen je Stück"),
        ColumnField::OrderVolume => pair("Order volume", "Bestellvolumen"),
        ColumnField::Weight => pair("Weight", "Gewicht"),
        ColumnField::WeightEach => pair("Weight each", "Gewicht je Stück"),
        ColumnField::Surface => pair("Surface", "Oberfläche"),
        ColumnField::BoardArea => pair("Board area, gross", "Plattenfläche, brutto"),
        ColumnField::RunningMetres => pair("Running metres", "Laufmeter"),
        ColumnField::OrderRunningMetres => pair("Order running metres", "Bestell-Laufmeter"),
        ColumnField::Price => pair("Price", "Preis"),
        ColumnField::OrderPrice => pair("Order price", "Bestellpreis"),
        ColumnField::Unpriced => pair("Without price", "Ohne Preis"),
        ColumnField::Unweighed => pair("Without weight", "Ohne Gewicht"),
        ColumnField::Comment => pair("Comment", "Bemerkung"),
        ColumnField::Attribute(key) | ColumnField::Unknown(key) => (key.clone(), key.clone()),
        ColumnField::Formula(formula) => {
            let en = formula.text(&|field| default_label(field).0, " ", '.');
            let de = formula.text(&|field| default_label(field).1, " ", ',');
            (en, de)
        }
        ColumnField::Share(inner) => {
            let (en, de) = default_label(inner);
            (format!("Share of {en}"), format!("Anteil {de}"))
        }
    }
}

fn cell(spec: &ColumnSpec, v: Val) -> Cell {
    match v {
        Val::Empty => Cell::Empty,
        Val::Text(s) => Cell::Text(s),
        Val::Int(i) => match spec.field.kind() {
            FieldKind::Text | FieldKind::Count => {
                if matches!(
                    spec.field,
                    ColumnField::Count
                        | ColumnField::Number
                        | ColumnField::Unpriced
                        | ColumnField::Unweighed
                ) {
                    Cell::Integer(i)
                } else {
                    Cell::Text(i.to_string())
                }
            }
            _ => Cell::Number {
                value: i as f64 * spec.effective_unit().map_or(1.0, Unit::factor),
                decimals: spec.effective_decimals(),
            },
        },
        Val::Num(x) => {
            let factor = match spec.field.kind() {
                FieldKind::Percent => 1.0,
                _ => spec.effective_unit().map_or(1.0, Unit::factor),
            };
            let decimals = spec.effective_decimals();
            let value = match spec.field {
                // The sum of an amount of money is the sum of the lines as they are read.
                _ if spec.field.is_money() => as_shown(x, decimals),
                ColumnField::Length
                | ColumnField::OrderLength
                | ColumnField::OrderWidth
                | ColumnField::OrderHeight => written(x, factor, decimals),
                _ => x * factor,
            };
            Cell::Number { value, decimals }
        }
    }
}

/// The number that is read where this one is written with so many decimals.
fn as_shown(value: f64, decimals: u8) -> f64 {
    let text = format!("{value:.*}", usize::from(decimals));
    text.parse().unwrap_or(value)
}

/// A number that somebody typed into a field, with as many decimals as it has there. Whatever checks, sorts or
/// writes such a field reads it with this: digits with a comma or a point, no exponent, no mark of thousands.
pub fn typed_number(text: &str) -> Option<Cell> {
    const MOST_DECIMALS: usize = 9;
    let text = text.trim().replace(',', ".");
    let decimals = text.split_once('.').map_or(0, |(_, rest)| rest.len());
    let digits = text.strip_prefix(['-', '+']).unwrap_or(&text);
    let is_plain = digits.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    // Beyond 15 digits a spreadsheet would change it: a long number of a delivery stays what it is.
    if !is_plain || decimals > MOST_DECIMALS || digits.len() > 15 {
        return None;
    }
    Some(Cell::Number {
        value: text.parse().ok()?,
        decimals: u8::try_from(decimals).ok()?,
    })
}

fn shown(c: &Cell) -> String {
    match c {
        Cell::Empty => String::new(),
        Cell::Text(t) => t.clone(),
        Cell::Integer(i) => i.to_string(),
        Cell::Number { value, decimals } => format!("{:.*}", usize::from(*decimals), value),
    }
}

fn sum_cells<'a>(spec: &ColumnSpec, cells: impl Iterator<Item = &'a Cell>) -> Cell {
    let mut int = 0i64;
    let mut float = 0.0;
    let mut any = false;
    let mut is_int = true;
    for c in cells {
        match c {
            Cell::Integer(i) => {
                int = int.saturating_add(*i);
                float += *i as f64;
                any = true;
            }
            Cell::Number { value, .. } => {
                float += value;
                is_int = false;
                any = true;
            }
            _ => {}
        }
    }
    if !any {
        Cell::Empty
    } else if is_int {
        Cell::Integer(int)
    } else {
        Cell::Number {
            value: float,
            decimals: spec.effective_decimals(),
        }
    }
}

/// Builds the list. Bad parts are errors; missing volumes and densities are reported in the result.
pub fn build_list(
    items: &[ListItem],
    layout: &ListLayout,
    ctx: &ListContext<'_>,
) -> Result<BuiltList> {
    layout.validate()?;
    ctx.oversize.validate()?;
    if items.len() > MAX_ITEMS {
        return Err(ListError::TooLarge("number of parts"));
    }
    let mut bodies = BodyOrders::default();
    let mut missing_volume = Vec::new();
    let mut unweighed = Unweighed::default();
    let mut rows: Vec<Row> = Vec::new();
    let classes = ctx
        .numbering
        .iter()
        .flat_map(|n| n.classes.iter().enumerate());
    let class_of: HashMap<u64, usize> = classes
        .flat_map(|(at, class)| class.elements.iter().map(move |id| (*id, at)))
        .collect();
    // Equal parts differ by the tolerance of the comparison. One row stands for all of them, so it has the longest.
    let mut columns = layout.columns.iter();
    let is_numbered = columns.any(|column| column.field == ColumnField::Number);
    let mut longest: HashMap<usize, f64> = HashMap::new();
    for item in items
        .iter()
        .filter(|i| is_numbered && layout.filter.takes(i))
    {
        if let Some(class) = class_of.get(&item.part.id) {
            let length = longest.entry(*class).or_insert(item.part.length);
            *length = length.max(item.part.length);
        }
    }
    let mut filtered = Vec::new();
    for item in items {
        if !layout.filter.takes(item) {
            filtered.push(item.part.id);
            continue;
        }
        item.part.validate()?;
        let number = ctx.numbering.and_then(|n| n.number_of(item.part.id));
        let class = class_of.get(&item.part.id).copied();
        let length = class.and_then(|class| longest.get(&class)).copied();
        let mut item = Cow::Borrowed(item);
        if let Some(length) = length.filter(|length| *length > item.part.length) {
            item.to_mut().part.length = length;
        }
        let (mut row, missing) = make_row(&item, ctx, number, &mut bodies);
        row.class = class;
        if layout.id == "material" && item.board.is_some() {
            // The metres of this list are those of the timbers, not mixed with boards.
            row.running = None;
        }
        if missing {
            missing_volume.push(item.part.id);
        }
        let count = item.quantity.max(1);
        unweighed.look_at(ctx.materials, item.part.id, &item.part.material, count);
        rows.push(row);
    }
    missing_volume.sort_unstable();

    let no_totals = HashMap::new();

    // Without any price there is no price column; without a part that lacks one there is no column
    // that counts them. A sum that leaves parts out says so beside it.
    let is_priced = rows.iter().any(|row| row.price.is_some());
    let all_priced = rows.iter().all(|row| row.price.is_some());
    // The same with weights, but that column comes by itself: nobody who made a list of their own thought of it.
    let is_partly_weighed = (rows.iter()).any(|row| row.weight.is_some())
        && rows.iter().any(|row| row.weight.is_none());
    let mut own = layout.clone();
    own.columns.retain(|spec| match spec.field {
        ColumnField::Price | ColumnField::OrderPrice => is_priced,
        ColumnField::Unpriced => is_priced && !all_priced,
        ColumnField::Unweighed => is_partly_weighed,
        _ => true,
    });
    let place = |own: &ListLayout, field: ColumnField| {
        own.columns.iter().position(|spec| spec.field == field)
    };
    // A formula such as price/count needs complete prices just as a price column does.
    let price_at = own.columns.iter().rposition(|spec| {
        spec.field
            .parts()
            .iter()
            .any(|field| matches!(field, ColumnField::Price | ColumnField::OrderPrice))
    });
    if is_priced
        && !all_priced
        && place(&own, ColumnField::Unpriced).is_none()
        && let Some(at) = price_at
    {
        own.columns
            .insert(at + 1, ColumnSpec::new(ColumnField::Unpriced));
    }
    if is_partly_weighed
        && place(&own, ColumnField::Unweighed).is_none()
        && let Some(at) = place(&own, ColumnField::Weight)
    {
        let beside = ColumnSpec::new(ColumnField::Unweighed);
        own.columns.insert(at + 1, beside);
    }
    // Boards are bought by the metre or by the area they cover: with them the order list says both.
    // Beside a price for what is bought the area is that of what is bought too, in a list of one's own as well.
    let is_order = (layout.columns.iter()).any(|spec| spec.field == ColumnField::OrderPrice);
    if is_order {
        for row in &mut rows {
            row.board_area = row.order_area;
        }
    }
    let has_boards = (rows.iter()).any(|row| row.board_area.is_some() && row.running.is_some());
    if has_boards
        && layout.id == "order"
        && let Some(at) = place(&own, ColumnField::OrderRunningMetres)
    {
        let area = ColumnSpec {
            label_de: Some("Fläche als Rechtecke".to_owned()),
            label_en: Some("Area as rectangles".to_owned()),
            ..ColumnSpec::new(ColumnField::BoardArea)
        };
        own.columns.insert(at + 1, area);
    }
    let layout = &own;

    let is_number = |field: &ColumnField| matches!(field, ColumnField::Attribute(key) if ctx.numbers.contains(key));
    // The cell of a row, where an own field of numbers has a number.
    let cell_of = |spec: &ColumnSpec, row: &Row, totals: &HashMap<String, f64>| match value(
        &spec.field,
        row,
        totals,
    ) {
        Val::Text(text) if is_number(&spec.field) => {
            typed_number(&text).unwrap_or(Cell::Text(text))
        }
        value => cell(spec, value),
    };
    // What the groups are, as their column shows it or would.
    let grouped: Vec<ColumnSpec> = (layout.group_by.iter())
        .map(|field| {
            let mut columns = layout.columns.iter();
            let shown = columns.find(|column| column.field == *field).cloned();
            shown.unwrap_or_else(|| ColumnSpec::new(field.clone()))
        })
        .collect();

    // Merge rows that look the same in every non-summing column and are in the same groups, whether the list shows
    // the groups or not: a row stands in one group, and its sums with it.
    if layout.merge_equal {
        // A formula is worked out for the row as it is in the end. What it is made of has to be the same there.
        let is_formula = |c: &&ColumnSpec| matches!(c.field, ColumnField::Formula(_));
        let within = layout.columns.iter().filter(is_formula);
        let within = within.flat_map(|c| c.field.parts());
        let within: Vec<ColumnSpec> = within.cloned().map(ColumnSpec::new).collect();
        let columns = layout.columns.iter().filter(|c| !is_formula(c));
        let columns = columns.chain(&grouped).chain(&within);
        let keyed: Vec<&ColumnSpec> = columns.filter(|c| !c.field.sums()).collect();
        let mut shown_fields = layout.columns.iter().flat_map(|c| c.field.parts());
        let shows_weight = shown_fields
            .any(|field| matches!(field, ColumnField::Weight | ColumnField::WeightEach));
        // Parts that differ stay apart where their number is shown, even if the rest reads the same. So do those with
        // and without a weight, or the weight of a row would be that of some of its parts.
        let mut index: HashMap<_, usize> = HashMap::new();
        let mut merged: Vec<Row> = Vec::new();
        for row in rows {
            let key: Vec<String> = keyed
                .iter()
                .map(|spec| shown(&cell_of(spec, &row, &no_totals)))
                .collect();
            let is_weighed = shows_weight && row.weight_each.is_some();
            let is_priced = price_at.is_some() && row.price.is_some();
            let key = (
                row.class.filter(|_| is_numbered),
                is_weighed,
                is_priced,
                key,
            );
            match index.get(&key).copied().and_then(|i| merged.get_mut(i)) {
                Some(target) => target.merge(&row),
                None => {
                    index.insert(key, merged.len());
                    merged.push(row);
                }
            }
        }
        rows = merged;
    }

    // Column totals for shares.
    let mut totals: HashMap<String, f64> = HashMap::new();
    for spec in &layout.columns {
        if let ColumnField::Share(inner) = &spec.field {
            let sum: f64 = rows
                .iter()
                .filter_map(|r| number_of(&value(inner, r, &no_totals)))
                .sum();
            totals.insert(inner.key(), sum);
        }
    }

    let group_text = |row: &Row, level: usize| -> String {
        let spec = grouped.get(level);
        spec.map_or_else(String::new, |spec| shown(&cell_of(spec, row, &totals)))
    };

    // Sort: group keys first, then the sort keys. The sort is stable.
    let sorted = |field: &ColumnField, row: &Row| match value(field, row, &totals) {
        Val::Text(text) if is_number(field) => match typed_number(&text) {
            Some(Cell::Number { value, .. }) => Val::Num(value),
            _ => Val::Text(text),
        },
        value => value,
    };
    rows.sort_by(|a, b| {
        let groups = layout.group_by.iter().enumerate().map(|(level, field)| {
            // `wand` and `Wand` are in the same place of the order, and still two groups.
            compare(&sorted(field, a), &sorted(field, b), false)
                .then_with(|| group_text(a, level).cmp(&group_text(b, level)))
        });
        let keys = layout.sort.iter().map(|key| {
            compare(
                &sorted(&key.field, a),
                &sorted(&key.field, b),
                key.descending,
            )
        });
        let mut orders = groups.chain(keys);
        orders
            .find(|order| *order != Ordering::Equal)
            .unwrap_or(Ordering::Equal)
    });

    let columns: Vec<TableColumn> = layout
        .columns
        .iter()
        .zip(column_keys(&layout.columns))
        .map(|(spec, key)| TableColumn {
            key,
            label: label(spec),
            unit: match spec.field.kind() {
                FieldKind::Percent => "%".to_owned(),
                _ => spec
                    .effective_unit()
                    .map_or_else(String::new, |u| u.symbol().to_owned()),
            },
            align: match spec.field.kind() {
                _ if is_number(&spec.field) => Align::Right,
                FieldKind::Text if !matches!(spec.field, ColumnField::Number) => Align::Left,
                _ => Align::Right,
            },
            sums: spec.field.sums(),
            width: spec.width,
        })
        .collect();

    let label_col = layout.columns.iter().position(|c| !c.field.sums());
    let sigma = "Σ";
    // What stands beside the sums of a group. One without a name says so, or it would look like the grand total.
    let group_name = |row: &Row, level: usize| -> String {
        let spec = grouped.get(level);
        // The number of an element says which one it is, its name says where to look for it.
        let by_number = spec.is_some_and(|spec| spec.field == ColumnField::ElementNumber);
        if let Some((number, name)) = row.element.as_ref().filter(|_| by_number) {
            return format!("{number} {name}").trim_end().to_owned();
        }
        match spec.map(|spec| (spec, cell_of(spec, row, &totals))) {
            Some(_) if by_number => match ctx.language {
                Language::German => "ohne Element".to_owned(),
                Language::English => "without element".to_owned(),
            },
            Some((spec, Cell::Empty)) => {
                let label = label(spec);
                match ctx.language {
                    Language::German => format!("ohne {}", label.de),
                    Language::English => format!("without {}", label.en.to_lowercase()),
                }
            }
            Some((_, cell @ Cell::Number { .. })) if ctx.language == Language::German => {
                shown(&cell).replace('.', ",")
            }
            Some((_, cell)) => shown(&cell),
            None => String::new(),
        }
    };
    let subtotal_row = |out: &[TableRow], first: usize, level: usize, name: &str| -> TableRow {
        let slice = out.get(first..).unwrap_or_default();
        let cells = layout
            .columns
            .iter()
            .enumerate()
            .map(|(i, spec)| {
                if spec.field.sums() {
                    sum_cells(
                        spec,
                        slice
                            .iter()
                            .filter(|r| r.kind == RowKind::Data)
                            .filter_map(|r| r.cells.get(i)),
                    )
                } else if Some(i) == label_col {
                    Cell::Text(format!("{sigma} {name}").trim_end().to_owned())
                } else {
                    Cell::Empty
                }
            })
            .collect();
        let rows = slice.iter().filter(|row| row.kind == RowKind::Data);
        TableRow {
            kind: RowKind::Subtotal { first, level },
            cells,
            elements: rows.flat_map(|row| &row.elements).copied().collect(),
        }
    };

    let depth = layout.group_by.len();
    let mut out: Vec<TableRow> = Vec::new();
    let mut starts: Vec<usize> = vec![0; depth];
    let mut previous: Option<&Row> = None;
    for row in &rows {
        if let Some(prev) = previous {
            let changed = (0..depth).find(|l| group_text(prev, *l) != group_text(row, *l));
            if let Some(top) = changed {
                for level in (top..depth).rev() {
                    let first = starts.get(level).copied().unwrap_or(0);
                    let name = group_name(prev, level);
                    let sub = subtotal_row(&out, first, level, &name);
                    out.push(sub);
                }
            }
            if let Some(top) = changed {
                for level in top..depth {
                    if let Some(slot) = starts.get_mut(level) {
                        *slot = out.len();
                    }
                }
            }
        }
        out.push(TableRow {
            kind: RowKind::Data,
            cells: layout
                .columns
                .iter()
                .map(|spec| cell_of(spec, row, &totals))
                .collect(),
            elements: row.elements.clone(),
        });
        previous = Some(row);
    }
    if let Some(prev) = previous {
        for level in (0..depth).rev() {
            let first = starts.get(level).copied().unwrap_or(0);
            let name = group_name(prev, level);
            let sub = subtotal_row(&out, first, level, &name);
            out.push(sub);
        }
    }

    let totals_row = if layout.grand_total {
        layout
            .columns
            .iter()
            .enumerate()
            .map(|(i, spec)| {
                if spec.field.sums() {
                    sum_cells(
                        spec,
                        out.iter()
                            .filter(|r| r.kind == RowKind::Data)
                            .filter_map(|r| r.cells.get(i)),
                    )
                } else if Some(i) == label_col {
                    Cell::Text(sigma.to_owned())
                } else {
                    Cell::Empty
                }
            })
            .collect()
    } else {
        Vec::new()
    };

    Ok(BuiltList {
        filtered,
        quantities: rows
            .iter()
            .map(|row| usize::try_from(row.count).unwrap_or_default())
            .collect(),
        table: ListTable {
            title: Message::new(layout.name_en.clone(), layout.name_de.clone()),
            head: Vec::new(),
            columns,
            rows: out,
            totals: totals_row,
            notes: if layout.shows(&ColumnField::OrderVolume)
                || layout.shows(&ColumnField::OrderPrice)
            {
                bodies.notes()
            } else {
                Vec::new()
            },
        },
        missing_volume,
        unweighed,
    })
}
