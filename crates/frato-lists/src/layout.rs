//! List layouts: data that says which columns a list has and how it is sorted, grouped and filtered.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::{ListError, Result};
use crate::formula::Formula;

/// Units a column can show. The kind of the column decides which are allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Mm,
    Cm,
    M,
    M2,
    M3,
    Kg,
}

impl Unit {
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::M => "m",
            Self::M2 => "m2",
            Self::M3 => "m3",
            Self::Kg => "kg",
        }
    }

    /// From the base unit (mm, mm2, mm3, kg) to this one.
    pub(crate) const fn factor(self) -> f64 {
        match self {
            Self::Mm | Self::Kg => 1.0,
            Self::Cm => 0.1,
            Self::M => 0.001,
            Self::M2 => 1e-6,
            Self::M3 => 1e-9,
        }
    }
}

/// What a field measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Count,
    Length,
    Area,
    Volume,
    Mass,
    Percent,
    /// An amount of money; the currency is the one of the prices.
    Money,
    /// What a formula gives. Which unit that is only its author knows.
    Number,
}

/// A value a column can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnField {
    Number,
    Name,
    Group,
    Subgroup,
    /// The colour given to the part.
    Colour,
    /// The name of the storey.
    Storey,
    /// The number of the element of a wall, a floor or a roof that the part is in, and what it is called.
    ElementNumber,
    Element,
    /// The assembly that the part is in, with its number and name.
    Assembly,
    Material,
    Role,
    Count,
    Width,
    Height,
    Length,
    OrderWidth,
    OrderHeight,
    OrderLength,
    /// Order length minus finished length.
    Allowance,
    /// Net volume of the row (all pieces).
    Volume,
    VolumeEach,
    /// Volume of the ordered sizes, all pieces.
    OrderVolume,
    Weight,
    WeightEach,
    /// Exact surface as the caller supplied it.
    Surface,
    /// Width times length of a panel.
    BoardArea,
    RunningMetres,
    OrderRunningMetres,
    /// What the row costs by the prices of its materials, for the net measures.
    Price,
    /// The same for the ordered sizes.
    OrderPrice,
    /// How many parts of the row have no price; beside a sum it says that the sum is not complete.
    Unpriced,
    /// How many parts of the row have no weight. A list with weights has it beside them as soon as some lack it.
    Unweighed,
    Comment,
    /// A user attribute by its key.
    Attribute(String),
    /// Percent of the total of another column.
    Share(Box<ColumnField>),
    /// Worked out from other fields.
    Formula(Box<Formula>),
    /// A field of a newer version; kept, shown empty.
    Unknown(String),
}

const NAMED: [(&str, ColumnField); 33] = [
    ("number", ColumnField::Number),
    ("name", ColumnField::Name),
    ("group", ColumnField::Group),
    ("subgroup", ColumnField::Subgroup),
    ("storey", ColumnField::Storey),
    ("element_number", ColumnField::ElementNumber),
    ("element", ColumnField::Element),
    ("assembly", ColumnField::Assembly),
    ("material", ColumnField::Material),
    ("colour", ColumnField::Colour),
    ("role", ColumnField::Role),
    ("count", ColumnField::Count),
    ("width", ColumnField::Width),
    ("height", ColumnField::Height),
    ("length", ColumnField::Length),
    ("order_width", ColumnField::OrderWidth),
    ("order_height", ColumnField::OrderHeight),
    ("order_length", ColumnField::OrderLength),
    ("allowance", ColumnField::Allowance),
    ("volume", ColumnField::Volume),
    ("volume_each", ColumnField::VolumeEach),
    ("order_volume", ColumnField::OrderVolume),
    ("weight", ColumnField::Weight),
    ("weight_each", ColumnField::WeightEach),
    ("surface", ColumnField::Surface),
    ("board_area", ColumnField::BoardArea),
    ("running_metres", ColumnField::RunningMetres),
    ("order_running_metres", ColumnField::OrderRunningMetres),
    ("price", ColumnField::Price),
    ("order_price", ColumnField::OrderPrice),
    ("unpriced", ColumnField::Unpriced),
    ("unweighed", ColumnField::Unweighed),
    ("comment", ColumnField::Comment),
];

impl ColumnField {
    /// Every field that a column can show, without the user attributes and the shares.
    pub fn all() -> impl Iterator<Item = Self> {
        NAMED.iter().map(|(_, field)| field.clone())
    }

    /// The units that a column of this field can have; empty if it has none.
    pub fn units(&self) -> Vec<Unit> {
        let all = [Unit::Mm, Unit::Cm, Unit::M, Unit::M2, Unit::M3, Unit::Kg];
        all.into_iter().filter(|unit| self.allows(*unit)).collect()
    }

    /// The text used in files and as column key.
    pub fn key(&self) -> String {
        match self {
            Self::Attribute(key) => format!("attr:{key}"),
            Self::Share(inner) => format!("share:{}", inner.key()),
            Self::Formula(formula) => format!("={}", formula.key()),
            Self::Unknown(key) => key.clone(),
            other => NAMED
                .iter()
                .find(|(_, field)| field == other)
                .map_or_else(String::new, |(name, _)| (*name).to_owned()),
        }
    }

    pub fn from_key(key: &str) -> Self {
        if let Some(found) = NAMED.iter().find(|(name, _)| *name == key) {
            return found.1.clone();
        }
        if let Some(rest) = key.strip_prefix("attr:") {
            return Self::Attribute(rest.to_owned());
        }
        if let Some(rest) = key.strip_prefix('=') {
            // Neither a formula nor a share is part of a formula, so this goes no deeper.
            let is_field = |word: &str| !word.starts_with('=') && !word.starts_with("share:");
            let name = |word: &str| is_field(word).then(|| Self::from_key(word));
            return match Formula::read(rest, &name) {
                Ok(formula) => Self::Formula(Box::new(formula)),
                Err(_) => Self::Unknown(key.to_owned()),
            };
        }
        // A share of a share is none, however many a hostile file has.
        if let Some(rest) = (key.strip_prefix("share:")).filter(|rest| !rest.starts_with("share:"))
        {
            let inner = Self::from_key(rest);
            // Shares of shares, of formulas and of text make no sense; keep the text, show nothing.
            return match inner.kind() {
                FieldKind::Text | FieldKind::Percent | FieldKind::Number => {
                    Self::Unknown(key.to_owned())
                }
                _ => Self::Share(Box::new(inner)),
            };
        }
        Self::Unknown(key.to_owned())
    }

    pub fn kind(&self) -> FieldKind {
        match self {
            Self::Number
            | Self::Name
            | Self::Group
            | Self::Subgroup
            | Self::Storey
            | Self::ElementNumber
            | Self::Element
            | Self::Assembly
            | Self::Material
            | Self::Colour
            | Self::Role
            | Self::Comment
            | Self::Attribute(_)
            | Self::Unknown(_) => FieldKind::Text,
            Self::Count | Self::Unpriced | Self::Unweighed => FieldKind::Count,
            Self::Price | Self::OrderPrice => FieldKind::Money,
            Self::Width
            | Self::Height
            | Self::Length
            | Self::OrderWidth
            | Self::OrderHeight
            | Self::OrderLength
            | Self::Allowance
            | Self::RunningMetres
            | Self::OrderRunningMetres => FieldKind::Length,
            Self::Surface | Self::BoardArea => FieldKind::Area,
            Self::Volume | Self::VolumeEach | Self::OrderVolume => FieldKind::Volume,
            Self::Weight | Self::WeightEach => FieldKind::Mass,
            Self::Share(_) => FieldKind::Percent,
            Self::Formula(_) => FieldKind::Number,
        }
    }

    /// The columns of this field add up in subtotals and totals.
    pub fn sums(&self) -> bool {
        if let Self::Formula(formula) = self {
            return formula.adds_up();
        }
        matches!(
            self,
            Self::Count
                | Self::Price
                | Self::OrderPrice
                | Self::Unpriced
                | Self::Unweighed
                | Self::Volume
                | Self::OrderVolume
                | Self::Weight
                | Self::Surface
                | Self::BoardArea
                | Self::RunningMetres
                | Self::OrderRunningMetres
                | Self::Share(_)
        )
    }

    /// The fields that a column of this one is made of: itself, or those of a formula or a share.
    pub fn parts(&self) -> Vec<&Self> {
        match self {
            Self::Formula(formula) => formula.fields(),
            Self::Share(inner) => vec![inner],
            field => vec![field],
        }
    }

    /// Whether it is money, or worked out from money.
    pub(crate) fn is_money(&self) -> bool {
        let is_formula = matches!(self, Self::Formula(_));
        let mut parts = self.parts().into_iter();
        (is_formula || self.kind() == FieldKind::Money)
            && parts.any(|part| part.kind() == FieldKind::Money)
    }

    pub(crate) fn default_unit(&self) -> Option<Unit> {
        match self.kind() {
            FieldKind::Length => Some(match self {
                Self::RunningMetres | Self::OrderRunningMetres => Unit::M,
                _ => Unit::Mm,
            }),
            FieldKind::Area => Some(Unit::M2),
            FieldKind::Volume => Some(Unit::M3),
            FieldKind::Mass => Some(Unit::Kg),
            _ => None,
        }
    }

    fn allows(&self, unit: Unit) -> bool {
        match self.kind() {
            FieldKind::Length => matches!(unit, Unit::Mm | Unit::Cm | Unit::M),
            FieldKind::Area => unit == Unit::M2,
            FieldKind::Volume => unit == Unit::M3,
            FieldKind::Mass => unit == Unit::Kg,
            _ => false,
        }
    }

    pub(crate) fn default_decimals(&self, unit: Option<Unit>) -> u8 {
        match (self.kind(), unit) {
            (FieldKind::Length, Some(Unit::Mm)) | (FieldKind::Percent, _) => 1,
            (FieldKind::Length, Some(Unit::Cm)) => 2,
            (FieldKind::Length | FieldKind::Area | FieldKind::Mass, _) => 3,
            (FieldKind::Volume, _) => 6,
            (FieldKind::Money | FieldKind::Number, _) => 2,
            _ => 0,
        }
    }
}

impl From<ColumnField> for String {
    fn from(field: ColumnField) -> Self {
        field.key()
    }
}

impl From<String> for ColumnField {
    fn from(key: String) -> Self {
        Self::from_key(&key)
    }
}

impl Serialize for ColumnField {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.key())
    }
}

impl<'de> Deserialize<'de> for ColumnField {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let key = String::deserialize(deserializer)?;
        Ok(Self::from_key(&key))
    }
}

/// One column of a layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "WrittenColumn")]
pub struct ColumnSpec {
    pub field: ColumnField,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<Unit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u8>,
    /// A heading of the user's own; empty means the standard one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_de: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_en: Option<String>,
    /// Width in characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// Keys of a newer file; kept. What a field of a newer version says about its unit is here too.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// A column as a file has it.
#[derive(Deserialize)]
struct WrittenColumn {
    field: ColumnField,
    #[serde(flatten)]
    rest: BTreeMap<String, serde_json::Value>,
}

impl TryFrom<WrittenColumn> for ColumnSpec {
    type Error = serde_json::Error;

    fn try_from(written: WrittenColumn) -> std::result::Result<Self, Self::Error> {
        let mut rest = written.rest;
        // Nobody here knows which units and decimals a field of a newer version may have.
        let is_known = !matches!(written.field, ColumnField::Unknown(_));
        let mut take = |key: &str| {
            let value = if is_known || key.starts_with("label") {
                rest.remove(key)
            } else {
                None
            };
            value.unwrap_or_default()
        };
        Ok(Self {
            unit: serde_json::from_value(take("unit"))?,
            decimals: serde_json::from_value(take("decimals"))?,
            label_de: serde_json::from_value(take("label_de"))?,
            label_en: serde_json::from_value(take("label_en"))?,
            width: serde_json::from_value(take("width"))?,
            field: written.field,
            extra: rest,
        })
    }
}

/// What the columns of a list are called where one of them is meant: the key of the field, and for another column
/// of the same field a number behind it, `length` and `length#2`.
pub fn column_keys(columns: &[ColumnSpec]) -> Vec<String> {
    let fields: Vec<String> = columns.iter().map(|column| column.field.key()).collect();
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut keys = Vec::new();
    for field in &fields {
        let numbered = (2..).map(|number| format!("{field}#{number}"));
        // An own field can have a name like that.
        let mut free = std::iter::once(field.clone())
            .chain(numbered.filter(|key| !fields.contains(key)))
            .filter(|key| !taken.contains(key));
        let key = free.next().unwrap_or_default();
        taken.insert(key.clone());
        keys.push(key);
    }
    keys
}

impl ColumnSpec {
    pub fn new(field: ColumnField) -> Self {
        Self {
            field,
            unit: None,
            decimals: None,
            label_de: None,
            label_en: None,
            width: None,
            extra: BTreeMap::new(),
        }
    }

    pub fn unit(mut self, unit: Unit) -> Self {
        self.unit = Some(unit);
        self
    }

    pub fn decimals(mut self, decimals: u8) -> Self {
        self.decimals = Some(decimals);
        self
    }

    pub(crate) fn effective_unit(&self) -> Option<Unit> {
        self.unit.or_else(|| self.field.default_unit())
    }

    pub(crate) fn effective_decimals(&self) -> u8 {
        self.decimals
            .unwrap_or_else(|| self.field.default_decimals(self.effective_unit()))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SortKey {
    pub field: ColumnField,
    #[serde(default)]
    pub descending: bool,
}

impl SortKey {
    pub fn up(field: ColumnField) -> Self {
        Self {
            field,
            descending: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionKind {
    Rect,
    Round,
    Panel,
}

/// Which parts the list takes. Several patterns of one kind are alternatives; the kinds all have to
/// match. `*` in a pattern stands for any text, case does not matter.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub names: Vec<String>,
    pub groups: Vec<String>,
    pub materials: Vec<String>,
    pub roles: Vec<String>,
    pub sections: Vec<SectionKind>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ListLayout {
    /// Stable id of a built-in layout, or the user's own.
    pub id: String,
    pub name_de: String,
    pub name_en: String,
    pub columns: Vec<ColumnSpec>,
    pub sort: Vec<SortKey>,
    /// Subtotals after each group; the groups are also sorted first.
    pub group_by: Vec<ColumnField>,
    pub filter: Filter,
    /// Equal rows (all non-summing cells the same as shown) become one row with a count.
    pub merge_equal: bool,
    pub grand_total: bool,
    /// The delivered layout that one of the user's own began with: names that are kept out of that list are kept
    /// out of this one too.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub base: String,
    /// Keys of a newer file; kept.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

const MAX_FILE: usize = 1 << 20;
const MAX_COLUMNS: usize = 100;
/// Longest name, heading, pattern and key of a field, in characters.
pub const MAX_LAYOUT_TEXT: usize = 80;
const MAX_KEY: usize = 200;
const MAX_PATTERNS: usize = 50;

impl ListLayout {
    /// Reads a stored layout. Unknown keys stay in `extra`.
    pub fn from_json(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_FILE {
            return Err(ListError::TooLarge("layout file"));
        }
        let layout: Self =
            serde_json::from_slice(bytes).map_err(|e| ListError::Layout(e.to_string()))?;
        layout.validate()?;
        Ok(layout)
    }

    pub fn to_json(&self) -> Result<Vec<u8>> {
        serde_json::to_vec_pretty(self).map_err(|e| ListError::Layout(e.to_string()))
    }

    pub fn validate(&self) -> Result<()> {
        if self.columns.is_empty() || self.columns.len() > MAX_COLUMNS {
            return Err(ListError::Layout("number of columns".into()));
        }
        if self.sort.len() > 20 || self.group_by.len() > 4 {
            return Err(ListError::Layout("too many sort or group keys".into()));
        }
        let is_text = |text: &str, most: usize| {
            text.chars().count() <= most && !text.contains(char::is_control)
        };
        let filter = &self.filter;
        let patterns = [
            &filter.names,
            &filter.groups,
            &filter.materials,
            &filter.roles,
        ];
        if patterns.iter().any(|list| {
            list.len() > MAX_PATTERNS || list.iter().any(|text| !is_text(text, MAX_LAYOUT_TEXT))
        }) || filter.sections.len() > MAX_PATTERNS
        {
            return Err(ListError::Layout("filter".into()));
        }
        let names = [&self.id, &self.name_de, &self.name_en, &self.base];
        if names.iter().any(|name| !is_text(name, MAX_KEY)) {
            return Err(ListError::Layout("name".into()));
        }
        let fields = self.columns.iter().map(|column| &column.field);
        let fields = fields.chain(self.sort.iter().map(|key| &key.field));
        if fields
            .chain(&self.group_by)
            .any(|field| !is_text(&field.key(), MAX_KEY))
        {
            return Err(ListError::Layout("name of a field".into()));
        }
        if (self.group_by.iter()).any(|field| matches!(field, ColumnField::Formula(_))) {
            return Err(ListError::Layout("groups by a formula".into()));
        }
        for column in &self.columns {
            let mut labels = column.label_de.iter().chain(&column.label_en);
            if labels.any(|label| !is_text(label, MAX_LAYOUT_TEXT)) {
                return Err(ListError::Layout("heading".into()));
            }
            if let Some(unit) = column.unit
                && !column.field.allows(unit)
            {
                return Err(ListError::Layout(format!(
                    "unit {} does not fit column {}",
                    unit.symbol(),
                    column.field.key()
                )));
            }
            if column.decimals.is_some_and(|d| d > 9) {
                return Err(ListError::Layout("more than 9 decimals".into()));
            }
            if column
                .width
                .is_some_and(|w| !(w.is_finite() && w > 0.0 && w <= 255.0))
            {
                return Err(ListError::Layout("column width".into()));
            }
        }
        Ok(())
    }

    /// Whether the list needs this field: in a column, or to sort and group by.
    pub fn shows(&self, field: &ColumnField) -> bool {
        let columns = self.columns.iter().map(|column| &column.field);
        let mut all = (columns.chain(&self.group_by)).chain(self.sort.iter().map(|key| &key.field));
        all.any(|own| own == field || own.parts().contains(&field))
    }

    pub fn name(&self, language: frato_command::Language) -> &str {
        match language {
            frato_command::Language::German => &self.name_de,
            frato_command::Language::English => &self.name_en,
        }
    }
}

fn layout(id: &str, de: &str, en: &str, fields: Vec<ColumnField>) -> ListLayout {
    ListLayout {
        id: id.to_owned(),
        name_de: de.to_owned(),
        name_en: en.to_owned(),
        columns: fields.into_iter().map(ColumnSpec::new).collect(),
        merge_equal: true,
        grand_total: true,
        ..ListLayout::default()
    }
}

/// Production list: one row per part number, with quantity, size, volume and weight.
pub fn production_layout() -> ListLayout {
    use ColumnField::*;
    ListLayout {
        sort: vec![SortKey::up(Number), SortKey::up(Name)],
        ..layout(
            "production",
            "Produktionsliste",
            "Production list",
            vec![
                Number, Count, Name, Group, Material, Width, Height, Length, VolumeEach, Volume,
                WeightEach, Weight, Price, Unpriced, Comment,
            ],
        )
    }
}

/// Order list: what to buy, in order sizes, per material and section, with subtotals per material.
pub fn order_layout() -> ListLayout {
    use ColumnField::*;
    ListLayout {
        sort: vec![
            SortKey::up(OrderWidth),
            SortKey::up(OrderHeight),
            SortKey::up(OrderLength),
        ],
        group_by: vec![Material],
        ..layout(
            "order",
            "Bestellliste",
            "Order list",
            vec![
                Material,
                OrderWidth,
                OrderHeight,
                OrderLength,
                Count,
                OrderRunningMetres,
                OrderVolume,
                OrderPrice,
                Unpriced,
            ],
        )
    }
}

/// Sheet list: panels only, with thickness, width, length and area.
pub fn sheet_layout() -> ListLayout {
    use ColumnField::*;
    ListLayout {
        sort: vec![
            SortKey::up(Material),
            SortKey::up(Height),
            SortKey::up(Width),
            SortKey::up(Length),
        ],
        filter: Filter {
            sections: vec![SectionKind::Panel],
            ..Filter::default()
        },
        ..layout(
            "sheets",
            "Plattenliste",
            "Sheet list",
            vec![
                Number, Count, Name, Material, Height, Width, Length, BoardArea, Volume, Weight,
            ],
        )
    }
}

/// Material summary: one row per material with quantity, running metres, volume, weight and share.
pub fn material_layout() -> ListLayout {
    use ColumnField::*;
    ListLayout {
        sort: vec![SortKey::up(Material)],
        ..layout(
            "material",
            "Materialzusammenstellung",
            "Material summary",
            vec![
                Material,
                Count,
                RunningMetres,
                Volume,
                Weight,
                Share(Box::new(Volume)),
                Price,
                Unpriced,
            ],
        )
    }
}

/// The built-in layouts.
pub fn builtin_layouts() -> Vec<ListLayout> {
    vec![
        production_layout(),
        order_layout(),
        sheet_layout(),
        material_layout(),
    ]
}
