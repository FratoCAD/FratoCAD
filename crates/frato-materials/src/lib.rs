//! The list of materials: what a name stands for (density, usual sizes, stock, price, look).
//!
//! One table is the only source for weights, usual sections, stock lengths and the colour of the
//! 3D view. It has three layers: the rows of the drawing, the rows of the user's profile and the
//! rows that ship with the program ([`own_rows`]). A name is looked up in that order, and the
//! first row that has it decides every field. A name that no layer has is never refused: it gets
//! the look of wood ([`Materials::look`]), but no weight ([`Materials::weigh`]).
//!
//! Specified in `docs/specs/materials.md`.

mod csv;
pub mod heat;
mod own;
mod pattern;
mod said;
mod source;
mod text;
mod words;

use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

pub use csv::{CsvError, CsvRows, Reading, from_csv, is_table, to_csv};
pub use own::own_rows;
pub use pattern::Pattern;
pub use source::{kept, source_de};
pub use text::{
    Read, number_text, number_words, numbers_text, pairs_text, parse_numbers, parse_pairs,
    parse_range, range_text, read_number, thousands_mark,
};

/// Most rows in one layer.
pub const MAX_ROWS: usize = 1000;
/// Longest text of a row, in characters.
pub const MAX_TEXT: usize = 80;
/// Most entries in one list of a row (aliases are limited to 20).
pub const MAX_LIST: usize = 200;
const MAX_ALIASES: usize = 20;
const MAX_NUMBER: f64 = 1e9;
const MAX_DENSITY: f64 = 30_000.0;
/// Longest text that says where the values come from, in characters.
const MAX_SOURCE: usize = 240;
/// The highest thermal conductivity, W/(mK). The best metal has less than half of it.
pub const MAX_LAMBDA: f64 = 1000.0;
/// The highest resistance to water vapour. Metal and glass have it: they let nothing through.
pub const MAX_MU: f64 = 1e7;
/// The highest heat capacity, J/(kgK). Water has 4200.
pub const MAX_CAPACITY: f64 = 10_000.0;
/// The largest air layer that stands for a foil, in metres.
pub const MAX_SD: f64 = 100_000.0;

/// What a material is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Solid timber.
    Solid,
    /// Glued timber.
    Glued,
    /// Wood-based sheet.
    Sheet,
    /// Boards and plaster of gypsum.
    Gypsum,
    Insulation,
    /// Concrete, masonry, mortar.
    Mineral,
    /// Continuous masonry, concrete or plaster when chosen for a new wall.
    Masonry,
    Concrete,
    Plaster,
    Covering,
    /// Foils, vapour barriers, roofing felt.
    Membrane,
    /// Steel and all other metal.
    Steel,
    Glass,
    #[default]
    Other,
}

impl Kind {
    /// Suitable for an unpartitioned course, not to be confused with solid timber.
    pub const fn continuous(self) -> bool {
        matches!(self, Self::Masonry | Self::Concrete | Self::Plaster)
    }

    /// The grain that a new row of this kind begins with.
    pub const fn usual_grain(self) -> Grain {
        match self {
            Self::Solid => Grain::Timber,
            Self::Glued => Grain::Glued,
            Self::Steel | Self::Glass | Self::Covering | Self::Membrane => Grain::Plain,
            Self::Sheet
            | Self::Gypsum
            | Self::Insulation
            | Self::Mineral
            | Self::Masonry
            | Self::Concrete
            | Self::Plaster
            | Self::Other => Grain::Board,
        }
    }
}

/// What a face shows where the material is cut, in the 3D view as on the sheets. The one place that decides
/// it is [`Materials::look`]; the patterns are described in `docs/specs/viewport.md`, "Cut faces".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Filling {
    /// Wood from one trunk. The grain runs along the X axis of the part.
    Timber,
    /// Wood in lamellas that lie one above the other along the Z axis of the part.
    Glued,
    Sheet,
    Gypsum,
    Insulation,
    Mineral,
    Covering,
    Membrane,
    Metal,
    Glass,
    #[default]
    Other,
}

impl Filling {
    /// Whether it has a grain, so that it matters in which direction it is cut.
    pub fn is_wood(self) -> bool {
        matches!(self, Self::Timber | Self::Glued)
    }

    /// Whether wood is cut across the grain. `steepness` is the cosine between the grain and the normal of the
    /// cut: up to 60 degrees off square, a carpenter sees end grain.
    pub fn is_across(steepness: f64) -> bool {
        steepness.abs() >= 0.5
    }

    /// Whether a layer is cut from face to face, and not opened nearly in its own plane. `steepness` is the
    /// cosine between the normals of the layer and of the cut.
    pub fn is_through(steepness: f64) -> bool {
        steepness.abs() < 0.866
    }

    /// The thickness of the lamellas in glued timber of this height: as near to 40 mm as equal ones allow.
    pub fn lamella(height: f64) -> f64 {
        const USUAL: f64 = 40.0;
        height / (height / USUAL).round().clamp(1.0, 1000.0)
    }

    /// What a kind says; none for [`Kind::Other`].
    fn of_kind(kind: Kind) -> Option<Self> {
        Some(match kind {
            Kind::Solid => Self::Timber,
            Kind::Glued => Self::Glued,
            Kind::Sheet => Self::Sheet,
            Kind::Gypsum => Self::Gypsum,
            Kind::Insulation => Self::Insulation,
            Kind::Mineral | Kind::Masonry | Kind::Concrete | Kind::Plaster => Self::Mineral,
            Kind::Covering => Self::Covering,
            Kind::Membrane => Self::Membrane,
            Kind::Steel => Self::Metal,
            Kind::Glass => Self::Glass,
            Kind::Other => return None,
        })
    }
}

/// What the 3D view shows of the surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grain {
    #[default]
    Timber,
    Glued,
    Planks,
    Strands,
    Board,
    Plain,
}

/// What a price is per.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    #[serde(rename = "m3")]
    CubicMetre,
    #[serde(rename = "m2")]
    SquareMetre,
    #[serde(rename = "m")]
    Metre,
    #[serde(rename = "piece")]
    Piece,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Price {
    pub amount: f64,
    pub unit: Unit,
}

/// One row of the table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Material {
    pub name: String,
    pub name_de: String,
    pub aliases: Vec<String>,
    pub kind: Kind,
    pub class: String,
    /// kg/m3.
    pub density: f64,
    /// Usual sections, width and height in mm.
    pub sections: Vec<[f64; 2]>,
    /// Usual thicknesses in mm.
    pub thicknesses: Vec<f64>,
    /// Usual sheet sizes, length and width in mm.
    pub sheets: Vec<[f64; 2]>,
    /// Stock lengths in mm; empty: the stock of the settings.
    pub stock: Vec<f64>,
    pub price: Option<Price>,
    /// `#rrggbb`; empty: a tone of wood chosen by the name.
    pub colour: String,
    pub grain: Grain,
    /// Design value of the thermal conductivity in W/(mK). None of these four is ever counted as zero when
    /// it is not known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lambda: Option<f64>,
    /// Resistance to water vapour, how many times that of still air: the lower and the higher value, for
    /// the moist and the dry material.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mu: Option<[f64; 2]>,
    /// Specific heat capacity in J/(kgK).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capacity: Option<f64>,
    /// For foils, which are sold by it: the air layer in metres that lets as much vapour through as the
    /// whole sheet, from and to. It counts before `mu`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sd: Option<[f64; 2]>,
    /// Whether somebody could say these four: then one that is missing is not known. Rows of older drawings and of
    /// imported files have a name and a density only, and get theirs from the shipped row of their name.
    #[serde(rename = "heat_said", skip_serializing_if = "std::ops::Not::not")]
    pub is_heat_said: bool,
    pub source: String,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            name: String::new(),
            name_de: String::new(),
            aliases: Vec::new(),
            kind: Kind::Other,
            class: String::new(),
            density: 0.0,
            sections: Vec::new(),
            thicknesses: Vec::new(),
            sheets: Vec::new(),
            stock: Vec::new(),
            price: None,
            colour: String::new(),
            grain: Grain::Timber,
            lambda: None,
            mu: None,
            capacity: None,
            sd: None,
            is_heat_said: false,
            source: String::new(),
        }
    }
}

fn number(value: f64) -> bool {
    value.is_finite() && value > 0.0 && value <= MAX_NUMBER
}

fn clip(text: &str) -> String {
    text.trim().chars().take(MAX_TEXT).collect()
}

/// The two values in their order, if both lie between these limits.
fn range(values: Option<[f64; 2]>, least: f64, most: f64) -> Option<[f64; 2]> {
    let [a, b] = values?;
    let good = |v: f64| v.is_finite() && (least..=most).contains(&v);
    (good(a) && good(b)).then(|| [a.min(b), a.max(b)])
}

fn pair_list(list: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let good = list.iter().filter(|p| p.iter().all(|v| number(*v)));
    good.take(MAX_LIST).copied().collect()
}

fn number_list(list: &[f64]) -> Vec<f64> {
    let good = list.iter().filter(|v| number(**v));
    good.take(MAX_LIST).copied().collect()
}

/// `#rrggbb` as three numbers from 0 to 1.
pub fn parse_colour(text: &str) -> Option<[f32; 3]> {
    let hex = text.trim().strip_prefix('#')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let part = |range: std::ops::Range<usize>| {
        let digits = hex.get(range)?;
        u8::from_str_radix(digits, 16)
            .ok()
            .map(|v| f32::from(v) / 255.0)
    };
    Some([part(0..2)?, part(2..4)?, part(4..6)?])
}

/// Three numbers from 0 to 1 as `#rrggbb`.
pub fn colour_text(rgb: [f32; 3]) -> String {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        byte(rgb[0]),
        byte(rgb[1]),
        byte(rgb[2])
    )
}

impl Material {
    /// Resolve old catalogue rows without rewriting their stored kind.
    pub fn course_kind(&self) -> Kind {
        if matches!(self.kind, Kind::Mineral | Kind::Gypsum)
            && let Some((_, at)) = own_index().exact.get(&normal(&self.name))
            && let Some(row) = own_rows().get(*at)
            && row.kind.continuous()
        {
            return row.kind;
        }
        self.kind
    }

    /// A row with only a name and a density, as the old drawings and files of other programs carry.
    pub fn bare(name: &str, density: f64) -> Self {
        Self {
            name: clip(name),
            density,
            ..Self::default()
        }
    }

    /// The row with everything cut to the limits, or `None` if it has no name or no usable density.
    /// Hostile input ends up here: nothing else enters a table.
    pub fn checked(&self) -> Option<Self> {
        let name = clip(&self.name);
        if name.is_empty() || !(self.density.is_finite() && self.density > 0.0) {
            return None;
        }
        let colour = parse_colour(&self.colour)
            .map(colour_text)
            .unwrap_or_default();
        let price = self
            .price
            .filter(|p| p.amount.is_finite() && p.amount >= 0.0 && p.amount <= MAX_NUMBER);
        let aliases = self
            .aliases
            .iter()
            .map(|a| clip(a))
            .filter(|a| !a.is_empty());
        Some(Self {
            name,
            name_de: clip(&self.name_de),
            aliases: aliases.take(MAX_ALIASES).collect(),
            kind: self.kind,
            class: clip(&self.class),
            density: self.density.min(MAX_DENSITY),
            sections: pair_list(&self.sections),
            thicknesses: number_list(&self.thicknesses),
            sheets: pair_list(&self.sheets),
            stock: number_list(&self.stock),
            price,
            colour,
            grain: self.grain,
            lambda: self.lambda.filter(|v| number(*v) && *v <= MAX_LAMBDA),
            mu: range(self.mu, 1.0, MAX_MU),
            capacity: self.capacity.filter(|v| number(*v) && *v <= MAX_CAPACITY),
            sd: range(self.sd, 0.001, MAX_SD),
            is_heat_said: self.is_heat_said,
            source: self.source.trim().chars().take(MAX_SOURCE).collect(),
        })
    }

    /// The row with the values for heat and moisture that it could not say, from the shipped row that has exactly
    /// its name.
    fn completed(mut self) -> Self {
        let hit = own_index().find(&self.name).filter(|(rank, _)| *rank == 0);
        let shipped = hit.and_then(|(_, at)| own_rows().get(at));
        // A complete 0.7 export may have old aliases. Compare before filling blanks:
        // even one edited property must keep the user's aliases and precedence.
        if let Some(current) = shipped
            && let Some(aliases) = own::former_aliases(&self.name)
            && self
                .aliases
                .iter()
                .map(String::as_str)
                .eq(aliases.iter().copied())
        {
            let mut former = current.clone();
            former.aliases.clone_from(&self.aliases);
            if self.says_the_same(&former) {
                self.aliases.clone_from(&current.aliases);
            }
        }
        if let Some(shipped) = shipped.filter(|_| !self.is_heat_said) {
            self.lambda = self.lambda.or(shipped.lambda);
            self.capacity = self.capacity.or(shipped.capacity);
            // Who says one of the two means it for vapour.
            if self.mu.is_none() && self.sd.is_none() {
                (self.mu, self.sd) = (shipped.mu, shipped.sd);
            }
        }
        self.is_heat_said = true;
        self
    }

    /// Whether both say the same. A row from a file or a command says what it knows about heat, a shipped one
    /// just has it; that is no difference.
    pub fn says_the_same(&self, other: &Self) -> bool {
        let is_heat_said = other.is_heat_said;
        let own = self.clone();
        Self {
            is_heat_said,
            ..own
        } == *other
    }

    /// Whether it is a shipped row as it was delivered, from a file with the whole list for instance. It counts
    /// less than a row that somebody wrote.
    pub fn is_as_shipped(&self) -> bool {
        let hit = own_index().exact.get(&normal(&self.name));
        let shipped = hit.and_then(|(_, at)| own_rows().get(*at));
        shipped.is_some_and(|shipped| {
            let has_name = normal(&shipped.name) == normal(&self.name);
            has_name && self.clone().completed().says_the_same(shipped)
        })
    }

    /// Whether its stock lengths are those that ship with the program, also in a row that somebody made for a price.
    pub fn has_shipped_stock(&self) -> bool {
        let hit = own_index().find(&self.name);
        let shipped = hit.and_then(|(_, at)| own_rows().get(at));
        shipped.is_some_and(|shipped| {
            shipped.stock == self.stock || (self.has_former_stock() && !shipped.stock.is_empty())
        })
    }

    /// Whether they are those that an earlier version shipped. Nothing tells whether somebody meant them.
    pub fn has_former_stock(&self) -> bool {
        self.stock == own::FORMER_STOCK
    }

    /// The same for its sheet sizes.
    pub fn has_shipped_sheets(&self) -> bool {
        let hit = own_index().find(&self.name);
        let shipped = hit.and_then(|(_, at)| own_rows().get(at));
        shipped.is_some_and(|shipped| shipped.sheets == self.sheets)
    }

    /// Every name the row is found by: both names and the aliases.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        let own = [self.name.as_str(), self.name_de.as_str()];
        own.into_iter()
            .chain(self.aliases.iter().map(String::as_str))
            .filter(|key| !key.trim().is_empty())
    }
}

/// Where a row was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    Drawing,
    Profile,
    Folder,
    Own,
}

/// What a material does to heat and moisture. What no layer knows is missing, never zero.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Physics {
    pub lambda: Option<f64>,
    pub mu: Option<[f64; 2]>,
    pub capacity: Option<f64>,
    pub sd: Option<[f64; 2]>,
    /// A foil without a thermal conductivity is too thin to count for heat.
    pub is_foil: bool,
}

/// What the 3D view and the sheets show for a material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub grain: Grain,
    /// What the faces show, finer than the grain where the material is known.
    pub pattern: Pattern,
    pub colour: [f32; 3],
    /// Where it is cut.
    pub filling: Filling,
}

/// Case and surrounding spaces do not matter.
fn normal(text: &str) -> String {
    text.trim().to_lowercase()
}

fn words(name: &str) -> impl Iterator<Item = &str> {
    let cut = |c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '[' | ']');
    name.split(cut).filter(|w| !w.is_empty())
}

/// `*` stands for any text.
fn glob(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(first) = parts.next() else {
        return false;
    };
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let mut parts = parts.peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return part.is_empty() || rest.ends_with(part);
        }
        match rest.find(part) {
            Some(at) => rest = rest.get(at + part.len()..).unwrap_or(""),
            None => return false,
        }
    }
    rest.is_empty()
}

/// How a name was found: 0 the exact name, 1 a word of it, 2 a pattern. Lower is better.
type Rank = u8;

/// What the keys of one layer point to.
#[derive(Debug, Clone, Default)]
struct Index {
    /// The place of the row that a name means, and how much that row counts for the name.
    exact: HashMap<String, (u8, usize)>,
    tokens: HashMap<String, usize>,
    wild: Vec<(String, usize)>,
}

impl Index {
    /// For the rows that ship.
    fn of_own(rows: &[Material]) -> Self {
        Self::build(rows, |_| true, |_, _| 0)
    }

    /// For the rows of a drawing or a profile. What somebody wrote goes before a shipped row that came along
    /// unchanged, and a name of a row before another name of one.
    fn of_layer(rows: &[Material]) -> Self {
        let copies: Vec<bool> = rows.iter().map(Material::is_as_shipped).collect();
        let is_copy = |at: usize| copies.get(at) == Some(&true);
        let mut index = Self::build(rows, is_copy, |at, is_name| {
            u8::from(!is_copy(at)) * 2 + u8::from(is_name)
        });
        index.wild.sort_by_key(|(_, at)| is_copy(*at));
        index
    }

    fn build(
        rows: &[Material],
        is_copy: impl Fn(usize) -> bool,
        weight: impl Fn(usize, bool) -> u8,
    ) -> Self {
        let mut index = Self::default();
        for (at, row) in rows.iter().enumerate() {
            let names = [normal(&row.name), normal(&row.name_de)];
            for key in row.keys() {
                let key = normal(key);
                if key.contains('*') {
                    index.wild.push((key, at));
                    continue;
                }
                let weight = weight(at, names.contains(&key));
                // Between equal ones the later row of a layer replaces the earlier one.
                let known = index.exact.get(&key);
                if known.is_none_or(|(known, _)| *known <= weight) {
                    index.exact.insert(key, (weight, at));
                }
            }
        }
        for (key, &(_, at)) in &index.exact {
            if (!is_copy(at) || own::is_word(key)) && words(key).next() == Some(key.as_str()) {
                index.tokens.insert(key.clone(), at);
            }
        }
        index
    }

    fn find(&self, name: &str) -> Option<(Rank, usize)> {
        let whole = normal(name);
        if whole.is_empty() {
            return None;
        }
        if let Some((_, at)) = self.exact.get(&whole) {
            return Some((0, *at));
        }
        let parts: Vec<&str> = words(&whole).collect();
        if let Some(at) = parts.iter().find_map(|word| self.tokens.get(*word)) {
            return Some((1, *at));
        }
        let fits =
            |pattern: &str| glob(pattern, &whole) || parts.iter().any(|word| glob(pattern, word));
        let pattern = self.wild.iter().find(|(pattern, _)| fits(pattern));
        pattern.map(|(_, at)| (2, *at))
    }
}

fn own_index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| Index::of_own(own_rows()))
}

/// The three layers of the table, with a lookup that is cheap for large lists.
#[derive(Debug, Clone, Default)]
pub struct Materials {
    drawing: Vec<Material>,
    profile: Vec<Material>,
    drawing_index: Index,
    profile_index: Index,
    folder: Vec<Material>,
    folder_index: Index,
    // A later catalogue refresh must not add a new match to a name already in use.
    folder_hits: HashMap<String, Option<(Rank, usize)>>,
}

impl PartialEq for Materials {
    fn eq(&self, other: &Self) -> bool {
        self.drawing == other.drawing
            && self.profile == other.profile
            && self.folder == other.folder
            && self.folder_hits == other.folder_hits
    }
}

impl Materials {
    /// Rows that fail [`Material::checked`] are dropped, and so are those beyond [`MAX_ROWS`].
    pub fn new(drawing: &[Material], profile: &[Material]) -> Self {
        Self::with_folder(drawing, profile, &[])
    }

    /// The workshop folder is a separate layer, never written back into the profile.
    pub fn with_folder(drawing: &[Material], profile: &[Material], folder: &[Material]) -> Self {
        let clean = |rows: &[Material]| -> Vec<Material> {
            rows.iter()
                .filter_map(Material::checked)
                .take(MAX_ROWS)
                .map(Material::completed)
                .collect()
        };
        let drawing = clean(drawing);
        let profile = clean(profile);
        let folder = clean(folder);
        Self {
            drawing_index: Index::of_layer(&drawing),
            profile_index: Index::of_layer(&profile),
            folder_index: Index::of_layer(&folder),
            folder_hits: HashMap::new(),
            folder,
            drawing,
            profile,
        }
    }

    /// Keep a used name bound to its original catalogue row or to no match.
    /// The caller retains the rows across history steps, including deletion and undo.
    pub fn bind_folder(&mut self, name: &str, original: Option<(u8, usize)>) {
        self.folder_hits.insert(normal(name), original);
    }

    /// The rank of the first match must not be changed by later aliases.
    pub fn folder_rank(&self, name: &str) -> Option<u8> {
        self.folder_index.find(name).map(|(rank, _)| rank)
    }

    pub fn drawing(&self) -> &[Material] {
        &self.drawing
    }

    pub fn profile(&self) -> &[Material] {
        &self.profile
    }

    pub fn folder(&self) -> &[Material] {
        &self.folder
    }

    /// The row a name stands for and the layer it came from. The exact name beats a word of the
    /// name, which beats a pattern; between equal hits the drawing beats the profile beats the folder beats the own rows.
    pub fn find(&self, name: &str) -> Option<(&Material, Layer)> {
        self.matches(name)
            .min_by_key(|(rank, layer, _)| (*rank, *layer))
            .map(|(_, layer, row)| (row, layer))
    }

    fn matches(&self, name: &str) -> impl Iterator<Item = (Rank, Layer, &Material)> + Clone {
        let hits = [
            (
                Layer::Drawing,
                self.drawing_index.find(name),
                self.drawing.as_slice(),
            ),
            (
                Layer::Profile,
                self.profile_index.find(name),
                self.profile.as_slice(),
            ),
            (
                Layer::Folder,
                self.folder_hits
                    .get(&normal(name))
                    .copied()
                    .unwrap_or_else(|| self.folder_index.find(name)),
                self.folder.as_slice(),
            ),
            (Layer::Own, own_index().find(name), own_rows()),
        ];
        hits.into_iter().filter_map(|(layer, hit, rows)| {
            let (rank, at) = hit?;
            Some((rank, layer, rows.get(at)?))
        })
    }

    /// The row that has exactly this name (either language, or one of its aliases that is no pattern), looked for
    /// in all layers.
    pub fn find_exact(&self, name: &str) -> Option<(&Material, Layer)> {
        let wanted = normal(name);
        let layers = [
            (Layer::Drawing, &self.drawing_index, self.drawing.as_slice()),
            (Layer::Profile, &self.profile_index, self.profile.as_slice()),
            (Layer::Folder, &self.folder_index, self.folder.as_slice()),
            (Layer::Own, own_index(), own_rows()),
        ];
        layers.into_iter().find_map(|(layer, index, rows)| {
            let (_, at) = index.exact.get(&wanted)?;
            Some((rows.get(*at)?, layer))
        })
    }

    /// The name in this language, if it is that of a shipped row; any other name as it is. `Fichte` is `Spruce`, although
    /// both are further names of one row.
    pub fn word(&self, name: &str, german: bool) -> String {
        let own = || name.to_owned();
        let Some((row, layer)) = self.find_exact(name) else {
            return own();
        };
        if layer != Layer::Own && !row.is_as_shipped() {
            return own();
        }
        let word = own::pair(row, name).map(|[en, de]| if german { de } else { en });
        word.filter(|word| !word.is_empty())
            .map_or_else(own, str::to_owned)
    }

    /// The name that something new gets whose usual material is this shipped one. `Larch` and `Lärche` are one
    /// material, so it is the word that a row of somebody's own has, else the one that the drawing uses already, else
    /// that of the language.
    pub fn usual_word(&self, name: &str, german: bool, used: &BTreeSet<String>) -> String {
        let shipped = own_index().exact.get(&normal(name));
        let row = shipped.and_then(|(_, at)| own_rows().get(*at));
        let Some([en, de]) = row.and_then(|row| own::pair(row, name)) else {
            return name.to_owned();
        };
        let (word, other) = if german { (de, en) } else { (en, de) };
        let is_own = |word: &str| {
            let found = self.find_exact(word);
            found.is_some_and(|(row, layer)| layer != Layer::Own && !row.is_as_shipped())
        };
        let is_used = |word: &str| used.iter().any(|own| normal(own) == normal(word));
        // Where both words say the same, the next question decides.
        let is_other = match (is_own(word), is_own(other)) {
            (false, true) => true,
            (true, false) => false,
            _ => is_used(other) && !is_used(word),
        };
        if is_other { other } else { word }.to_owned()
    }

    /// The values for heat and moisture of a name, from the row that the name finds. Where only a word or a pattern
    /// finds it, a value that the name says otherwise is not known: `PUR 030` is not the shipped `PUR 025`.
    pub fn physics(&self, name: &str) -> Physics {
        let Some((row, _)) = self.find(name) else {
            return Physics {
                is_foil: no_wood(name) == Some(Filling::Membrane),
                ..Physics::default()
            };
        };
        let mut out = Physics {
            lambda: row.lambda,
            mu: row.mu,
            capacity: row.capacity,
            sd: row.sd,
            is_foil: filling_of(row, name) == Filling::Membrane,
        };
        let whole = normal(name);
        if row.keys().any(|key| normal(key) == whole) {
            return out;
        }
        if matches!(
            row.kind,
            Kind::Insulation | Kind::Mineral | Kind::Masonry | Kind::Concrete | Kind::Plaster
        ) && let Some(lambda) = row.lambda
            && said::lambdas(&whole).any(|said| (said - lambda).abs() > 1e-6)
        {
            out.lambda = None;
        }
        let is_other = |said: Option<f64>, known: Option<[f64; 2]>| {
            said.is_some_and(|said| !known.is_some_and(|[from, to]| (from..=to).contains(&said)))
        };
        if is_other(said::after(&whole, &["sd"]), row.sd)
            || is_other(said::after(&whole, &["µ", "μ", "mu"]), row.mu)
        {
            (out.mu, out.sd) = (None, None);
        }
        out
    }

    /// Every row of the layers, the drawing first; the shipped rows only with `all`, by kind and name.
    pub fn rows(&self, all: bool) -> Vec<(&Material, Layer)> {
        let mut out: Vec<(&Material, Layer)> = Vec::new();
        out.extend(self.drawing.iter().map(|row| (row, Layer::Drawing)));
        out.extend(self.profile.iter().map(|row| (row, Layer::Profile)));
        out.extend(self.folder.iter().map(|row| (row, Layer::Folder)));
        if all {
            let mut own: Vec<&Material> = own_rows().iter().collect();
            own.sort_by_cached_key(|row| (row.kind.place(), normal(&row.name)));
            out.extend(own.into_iter().map(|row| (row, Layer::Own)));
        }
        out
    }

    /// The rows for a file, and the names of those that are not in it. Whoever reads the file has one layer instead
    /// of four, so a name stands only in the row that wins it here; a row that wins none of its names is left out.
    pub fn for_file(&self) -> (Vec<Material>, Vec<String>) {
        let (mut rows, mut lost) = (Vec::new(), Vec::new());
        for row in self.written() {
            // A shipped row never goes before one of somebody's own, and is known to whoever reads it.
            if row.is_as_shipped() {
                rows.push(row.clone());
                continue;
            }
            let wins = |name: &str| {
                let found = self.find_exact(name);
                found.is_some_and(|(found, _)| std::ptr::eq(found, row))
            };
            let mut own = row.clone();
            own.aliases
                .retain(|alias| alias.contains('*') || wins(alias));
            if !wins(&own.name_de) {
                own.name_de.clear();
            }
            if !wins(&own.name) {
                let alias = own.aliases.iter().position(|alias| !alias.contains('*'));
                own.name = match alias {
                    _ if !own.name_de.is_empty() => own.name_de.clone(),
                    Some(at) => own.aliases.remove(at),
                    None => {
                        lost.push(row.name.clone());
                        continue;
                    }
                };
            }
            rows.push(own);
        }
        (rows, lost)
    }

    /// Every name with the row that counts. What somebody wrote stands behind what counts less: whoever reads the
    /// file takes the later line.
    fn written(&self) -> Vec<&Material> {
        let layers = [
            self.drawing.as_slice(),
            &self.profile,
            &self.folder,
            own_rows(),
        ];
        let mut seen = std::collections::HashSet::new();
        let mut kept: Vec<Vec<&Material>> = Vec::new();
        for layer in layers {
            let own = layer
                .iter()
                .rev()
                .filter(|row| seen.insert(normal(&row.name)));
            let mut own: Vec<&Material> = own.collect();
            own.reverse();
            kept.push(own);
        }
        let shipped = kept.pop().unwrap_or_default();
        kept.into_iter().rev().flatten().chain(shipped).collect()
    }

    /// The density to weigh with, in kg/m3. A name in no layer has none: nobody knows what it weighs.
    pub fn weigh(&self, name: &str) -> Option<f64> {
        self.find(name).map(|(row, _)| row.density)
    }

    /// Look for a price in layer order. A grade alone can price another name
    /// of the same product, not a different product containing that grade.
    pub fn price(&self, name: &str) -> Option<Price> {
        let mut hits = self.matches(name);
        let (best, _, product) = hits
            .clone()
            .min_by_key(|(rank, layer, _)| (*rank, *layer))?;
        // KVH C24 identifies the product by KVH. A trailing C24 alone does not
        // identify a workshop product with an exact name of its own.
        let shipped = |name: &str| {
            let key = normal(name);
            let exact = |key: &str| own_index().exact.get(key).map(|(_, at)| *at);
            exact(&key).or_else(|| words(&key).next().and_then(exact))
        };
        hits.find_map(|(rank, _, row)| {
            let price = row.price?;
            if rank == best {
                return Some(price);
            }
            if rank != 1 {
                return None;
            }
            let at = shipped(name)?;
            (shipped(&product.name) == Some(at) && shipped(&row.name) == Some(at)).then_some(price)
        })
    }

    /// Whether any row of the drawing, profile or folder has a price: only then do lists get a price column.
    pub fn has_prices(&self) -> bool {
        let rows = self.drawing.iter().chain(&self.profile).chain(&self.folder);
        rows.into_iter().any(|row| row.price.is_some())
    }

    /// Grain, colour and cut face. A name in no layer is wood, in one of a few tones that
    /// the letters of the name choose, always the same; unless it says plainly that it is no wood
    /// (a foil, a membrane, air): that one is a neutral grey.
    pub fn look(&self, name: &str) -> Look {
        // The tone of the row of C24 as it is stored in hex, so that both look the same.
        const SOFTWOOD: [f32; 3] = [204.0 / 255.0, 158.0 / 255.0, 102.0 / 255.0];
        const TONES: [[f32; 3]; 4] = [
            [0.86, 0.71, 0.50],
            [0.76, 0.58, 0.38],
            [0.78, 0.68, 0.52],
            [0.70, 0.55, 0.39],
        ];
        if let Some((row, _)) = self.find(name) {
            let colour = parse_colour(&row.colour).unwrap_or(SOFTWOOD);
            return Look {
                grain: row.grain,
                pattern: pattern::pattern_of(row, name),
                colour,
                filling: filling_of(row, name),
            };
        }
        if let Some(filling) = no_wood(name) {
            return Look {
                grain: Grain::Plain,
                pattern: Pattern::Plain,
                colour: [0.68, 0.68, 0.68],
                filling,
            };
        }
        let name = name.trim();
        let sum = name.bytes().fold(0, |sum, byte| sum + usize::from(byte));
        let tone = TONES.get(sum % TONES.len()).filter(|_| !name.is_empty());
        Look {
            grain: Grain::Timber,
            pattern: Pattern::Timber,
            colour: tone.copied().unwrap_or(SOFTWOOD),
            filling: Filling::Timber,
        }
    }
}

/// What the cut face of a row shows, found by this name. Rows of old drawings and of imported files have no
/// kind; for them the program's own rows are asked, then the words of the name, then the grain.
fn filling_of(row: &Material, name: &str) -> Filling {
    let own = || {
        let (_, at) = own_index().find(name)?;
        Filling::of_kind(own_rows().get(at)?.kind)
    };
    let by_grain = || match row.grain {
        Grain::Timber | Grain::Planks => Filling::Timber,
        Grain::Glued => Filling::Glued,
        Grain::Strands => Filling::Sheet,
        Grain::Board | Grain::Plain => Filling::Other,
    };
    Filling::of_kind(row.kind)
        .or_else(own)
        .or_else(|| no_wood(name))
        .unwrap_or_else(by_grain)
}

/// What a name in no layer is if it says plainly that it is no wood. Only the look uses it; the weight of
/// such a name is still the general one, and the list says so.
fn no_wood(name: &str) -> Option<Filling> {
    use Filling::{Membrane, Other};
    const WORDS: [(&str, Filling); 20] = [
        ("*schaum*", Other),
        ("*foam*", Other),
        ("folie*", Membrane),
        ("foil*", Membrane),
        ("membran*", Membrane),
        ("*bahn", Membrane),
        ("dampf*", Membrane),
        ("vapour*", Membrane),
        ("vapor*", Membrane),
        ("pappe*", Membrane),
        ("bitumen*", Membrane),
        ("pe-*", Membrane),
        ("vlies*", Membrane),
        ("luft*", Other),
        ("air", Other),
        ("pvc*", Other),
        ("kunststoff*", Other),
        ("plastic*", Other),
        ("gummi*", Other),
        ("rubber", Other),
    ];
    let whole = normal(name);
    let mut words = words(&whole);
    words.find_map(|word| {
        let hit = WORDS.iter().find(|(pattern, _)| glob(pattern, word))?;
        Some(hit.1)
    })
}

#[cfg(test)]
mod tests;
