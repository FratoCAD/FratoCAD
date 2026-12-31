use std::{collections::BTreeMap, path::PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Message, Text};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectRef {
    Element(u64),
    Joint(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementKind {
    Beam,
    RoundBeam,
    Panel,
    /// Its profile is a name, such as `HEB 160`.
    SteelBeam,
    /// A solid or a surface that another program made.
    Body,
}

impl ElementKind {
    /// Whether it can be made longer or shorter at either end.
    pub const fn is_bar(self) -> bool {
        matches!(self, Self::Beam | Self::RoundBeam | Self::SteelBeam)
    }
}

/// An element as the inspector and the element list show it.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementView {
    pub id: u64,
    pub kind: ElementKind,
    pub name: String,
    pub group: String,
    pub subgroup: String,
    /// The name of the storey it is in; empty if none is known.
    pub storey: String,
    pub material: String,
    /// The colour that was given to it, `#rrggbb`; empty if it has none of its own.
    pub colour: String,
    pub comment: String,
    pub user: BTreeMap<String, String>,
    /// Millimetres. For a panel: the size of its bounding rectangle and its thickness as height.
    pub length: f64,
    pub width: f64,
    pub height: f64,
    /// The profile of a steel beam, such as `HEB 160`; else empty. Width and height are those of the box around it.
    pub profile: String,
    /// The length to saw, as the lists have it: from the first to the last point of the finished part, with
    /// tenons and what else a joint adds at the ends, and without what a cut takes from them.
    /// None while the parts are still being worked out.
    pub cut_length: Option<f64>,
    /// Auxiliary elements do not appear in lists.
    pub auxiliary: bool,
    /// Bought parts are auxiliary, but they are drawn, weighed and exported.
    pub bought: bool,
    pub visible: bool,
    pub selected: bool,
    /// The production number (drawings, cutting).
    pub part_number: Option<u32>,
    /// The order number (buying timber); left and right hand parts share it.
    pub order_number: Option<u32>,
    /// What holds a sheet that has a rule for it, and how many, such as `Kl 1,8x65 e = 150 / 300: 62`.
    pub fastening: Option<Message>,
}

/// Where an element lies in the world as it is modelled, before joints lengthen or cut it.
/// Millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaceView {
    /// The reference corner at both ends of the length, as `beam.create` takes them.
    pub start: [f64; 3],
    pub end: [f64; 3],
    /// Unit vectors: from start to end, and the side the height (of a panel: the thickness) grows
    /// to. The width grows along `up` cross `axis`.
    pub axis: [f64; 3],
    pub up: [f64; 3],
    /// The smallest and the largest corner of the box along the axes of the world.
    pub low: [f64; 3],
    pub high: [f64; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct JointView {
    pub id: u64,
    pub label: Text,
    pub elements: Vec<u64>,
    pub enabled: bool,
    /// Why the joint has no effect at the moment.
    pub issue: Option<Message>,
    /// The command that changes this joint, and its current parameters.
    pub edit_command: &'static str,
    pub params: Value,
    /// What the work belongs to: the parameter that changes it, and a word such as `opening 1`.
    pub references: Vec<(&'static str, Message)>,
    /// Of a joint that a rule sets, or that somebody changed since.
    pub by_rule: Option<ByRuleView>,
}

/// Where a joint comes from that nobody drew.
#[derive(Debug, Clone, PartialEq)]
pub struct ByRuleView {
    /// Which rule it is, or that somebody changed it.
    pub said: Message,
    /// The command with its values that gives it back to the rule; none if it follows it.
    pub follow: Option<(&'static str, Value)>,
}

/// Named values for one command, stored in the drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct PresetView {
    /// The command that takes the preset.
    pub command: String,
    pub name: String,
    pub params: Value,
}

/// An assembly: elements that belong together, with a name and a number.
#[derive(Debug, Clone, PartialEq)]
pub struct AssemblyView {
    pub id: u64,
    pub name: String,
    pub number: Option<u32>,
    /// Stands before the number.
    pub prefix: String,
    pub comment: String,
    /// The members move, copy and are selected together.
    pub joined: bool,
    /// The elements that belong to this assembly directly.
    pub elements: Vec<u64>,
    /// The assemblies inside this one.
    pub children: Vec<u64>,
    /// The assembly this one is part of.
    pub parent: Option<u64>,
}

impl AssemblyView {
    /// The number as it is written, with what stands before it.
    pub fn label(&self) -> String {
        let number = self.number.map(|number| format!("{}{number}", self.prefix));
        number.unwrap_or_default()
    }
}

/// How an element of a wall, a floor or a roof hangs at the crane.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BalanceView {
    pub name: String,
    /// The number that the element has in the element list and on its sheet.
    pub number: Option<u32>,
    /// In whole kilograms, rounded up. The first of the lines says what it leaves out, or why there is none: then
    /// there are only the points that somebody put, without loads.
    pub weight: Option<f64>,
    /// Of gravity.
    pub centre: Option<[f64; 3]>,
    /// From here the places in it are counted: one corner, or one for each of the two ways.
    pub starts: Vec<[f64; 3]>,
    /// Where the slings are fixed, from left to right; none if nothing can carry it.
    pub points: Vec<LiftView>,
    /// What is to be said about it: the weight with what it leaves out, the points, how far it hangs out of level,
    /// and what all this assumes.
    pub lines: Vec<Message>,
}

/// A lifting point.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LiftView {
    pub place: [f64; 3],
    /// The most that it carries straight down on slings of one length, in whole kilograms and rounded up. None if one
    /// of the points can come to carry everything, or if the element can turn over.
    pub weight: Option<f64>,
    /// The most that its sling pulls, in the same way.
    pub pull: Option<f64>,
    /// An element of a roof is lifted lying and in its pitch: the way in which its sling pulls so much.
    pub way: Option<Text>,
}

/// Something that is made from a few values and keeps its parts in line with them, such as walls.
#[derive(Debug, Clone, PartialEq)]
pub struct ConstructionView {
    pub id: u64,
    pub name: String,
    /// What it is: `walls`.
    pub kind: &'static str,
    /// The values it is made from, for walls each wall and opening with its number, and with each
    /// wall the elements it consists of.
    pub params: Value,
    /// Every element that belongs to it.
    pub elements: Vec<u64>,
}

/// A group of construction details that walls can be built with.
#[derive(Debug, Clone, PartialEq)]
pub struct DetailGroupView {
    /// Of its own, whatever it is called.
    pub id: String,
    /// What the commands take for its name.
    pub name: Message,
    /// One more with every change.
    pub state: u32,
    /// The state that is kept for all drawings if that is a higher one.
    pub newer: Option<u32>,
    pub in_drawing: bool,
    /// Kept for all drawings.
    pub in_profile: bool,
    pub in_folder: bool,
    /// Comes with the program and was not changed.
    pub is_shipped: bool,
    /// New walls are built with it.
    pub is_chosen: bool,
    pub note: Message,
    /// The build-ups of outer and of inner walls as the commands take them, if the group has them.
    pub layers: Option<Message>,
    pub inner_layers: Option<Message>,
    pub details: Vec<DetailView>,
    /// The numbers of the walls that were built with it, and of those that have an older state of it.
    pub walls: Vec<u32>,
    pub older: Vec<u32>,
    /// The same of the roofs whose joints follow it.
    pub roofs: Vec<u32>,
    pub older_roofs: Vec<u32>,
}

/// A detail of a group.
#[derive(Debug, Clone, PartialEq)]
pub struct DetailView {
    /// As `detail.rule` takes it, for example `inner_corner`.
    pub situation: &'static str,
    /// What the situation is called.
    pub title: Message,
    pub name: Message,
    /// The one that is taken if no other is chosen for a place.
    pub is_usual: bool,
    /// Its values as parameters of `detail.rule`.
    pub params: Value,
    /// What somebody drew; empty if it is made by rules.
    pub parts: Vec<DetailPartView>,
}

/// A part of a drawn detail.
#[derive(Debug, Clone, PartialEq)]
pub struct DetailPartView {
    /// As `detail.part` takes it.
    pub part: u32,
    pub name: String,
    /// How it is held, in one sentence.
    pub held: Message,
    /// The same as `detail.part` takes it, along the wall, upwards and across.
    pub ways: [&'static str; 3],
}

/// A small picture of a detail, in millimetres with Y up.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DetailPicture {
    /// The corners of the part that is shown.
    pub low: [f64; 2],
    pub high: [f64; 2],
    /// In the order in which they are drawn.
    pub shapes: Vec<PictureShape>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PictureShape {
    /// A closed line around it.
    pub outline: Vec<[f64; 2]>,
    /// The picture cuts through it; otherwise it is seen behind.
    pub is_cut: bool,
    /// A timber, not a sheet.
    pub is_timber: bool,
}

/// A saved view: what is shown, and what the window keeps with it.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedViewView {
    /// Session only. Compare with `Arc::ptr_eq` to follow a rename; the unit value does not affect equality.
    pub identity: std::sync::Arc<()>,
    pub name: String,
    /// The elements that were hidden, for a view that stores them.
    pub hidden: Option<Vec<u64>>,
    /// `name`, `group`, `material` or `assembly` and the text to look for, for a view that filters.
    pub filter: Option<(String, String)>,
    /// Camera, display mode and work plane as the window stored them, or null.
    pub scene: Value,
}

/// A construction aid: a line, a point, a rectangle, a building grid or a dimension. Never part of a list.
#[derive(Debug, Clone, PartialEq)]
pub struct AidView {
    pub id: u64,
    /// `line`, `point`, `rectangle`, `grid` or `dimension`.
    pub kind: &'static str,
    /// World points in millimetres: two for a line, one for a point, four corners for a rectangle,
    /// two ends per axis for a grid, those on its line for a dimension.
    pub points: Vec<[f64; 3]>,
    /// A line that goes on without end in both directions.
    pub endless: bool,
    /// The names of the axes of a grid, in the order of their points.
    pub labels: Vec<String>,
}

/// A layer of a plan.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanLayerView {
    pub name: String,
    /// The colour of the layer in the file, `#rrggbb`.
    pub colour: String,
    pub shown: bool,
    /// How many chains of lines it has.
    pub chains: usize,
}

/// A plan that lies under the model, for the list of plans.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanView {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    /// A point of the plane the plan lies in, and its two axes (the plane's normal is x cross y).
    pub origin: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
    /// Shift in the plane in millimetres, and the turn in radians.
    pub shift: [f64; 2],
    pub turn: f64,
    /// The lower left and upper right corner in the plane's own coordinates (shift and turn
    /// included), millimetres; `None` for an empty plan.
    pub extent: Option<([f64; 2], [f64; 2])>,
    pub layers: Vec<PlanLayerView>,
    pub points: usize,
    pub texts: usize,
}

/// One row of the table of names: how parts of this name are treated.
#[derive(Debug, Clone, PartialEq)]
pub struct NameView {
    /// The name, or a pattern in which `*` stands for any text.
    pub pattern: String,
    /// A row that comes with the program; the user's rows win over it.
    pub built_in: bool,
    /// `production` or `auxiliary`; `None` leaves the role of the part.
    pub role: Option<&'static str>,
    /// `auto`, `beam`, `column`, `member`, `plate` or `covering`; `None` leaves it open.
    pub ifc: Option<&'static str>,
    /// The ids of the lists it appears in; `None` is all of them.
    pub lists: Option<Vec<String>>,
    /// `#rrggbb`.
    pub colour: Option<String>,
    /// Oversize in length, width and height, millimetres.
    pub add: [f64; 3],
    /// The length is rounded up to a multiple of this; 0 does not round.
    pub round_to: f64,
}

/// One row of the list of materials, as the window shows and changes it.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialView {
    pub name: String,
    pub name_de: String,
    /// Other names that are no patterns, which find this row too.
    pub aliases: Vec<String>,
    /// `drawing`, `profile`, `folder` or `own` (the rows that come with the program).
    pub layer: &'static str,
    /// `solid`, `glued`, `sheet`, `gypsum`, `insulation`, `mineral`, `covering`, `membrane`, `steel`, `glass`
    /// or `other`.
    pub kind: &'static str,
    pub class: String,
    /// kg/m3.
    pub density: f64,
    /// Thermal conductivity in W/(mK); like the three below it is missing if nobody knows it.
    pub lambda: Option<f64>,
    /// Resistance to water vapour, `50` or `20/50`; empty if it is not known.
    pub mu: String,
    /// J/(kgK).
    pub capacity: Option<f64>,
    /// Of a foil, in metres, `2` or `0.25/25`; empty if it is not known.
    pub sd: String,
    /// Usual sections as one writes them, `60x120 80x160`.
    pub sections: String,
    /// Stock lengths as one writes them, `5000 13000`.
    pub stock: String,
    pub price: Option<f64>,
    /// `m3`, `m2`, `m` or `piece`; only with a price.
    pub unit: Option<&'static str>,
    /// `#rrggbb`, or empty.
    pub colour: String,
    /// `timber`, `glued`, `planks`, `strands`, `board` or `plain`.
    pub grain: &'static str,
    /// What the 3D view shows for it: the same word, or a finer one as `brick` or `wool`.
    pub pattern: &'static str,
    pub source: String,
    /// The same in German.
    pub source_de: String,
    /// Another layer has a row of the same name, which this one hides.
    pub hidden: bool,
}

/// An own field of the drawing: the title of an attribute and the values it is offered with.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldView {
    pub key: String,
    pub title: Message,
    /// `text` or `number`.
    pub kind: &'static str,
    /// The values the field may take; empty if any.
    pub allowed: Vec<String>,
    /// The values the elements of the drawing carry now, sorted.
    pub used: Vec<String>,
    /// The text that fills it from other data of an element; nobody types a value then.
    pub fill: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DocumentState {
    pub path: Option<PathBuf>,
    /// There are changes that are not saved.
    pub modified: bool,
    /// What undo would take back.
    pub undo: Option<Message>,
    pub redo: Option<Message>,
    /// Grows with every change of the model, visibility or selection.
    pub revision: u64,
    /// Grows with everything the answers of the session hang on besides the selection, also when volumes and
    /// lengths come later than the command. If only `revision` has grown, other elements are selected and
    /// nothing else is different.
    pub content: u64,
    /// The number of the state that the drawing is in. Every command that changes the drawing makes a state with a
    /// number of its own; undo and redo bring the number back with the state. What is selected or hidden does not
    /// count. Only within one `drawing`.
    pub state: u64,
    /// Another number as soon as another drawing is open.
    pub drawing: u64,
}

/// One of the lists the session can make of the parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListKind {
    /// What `list.export` calls it.
    pub id: String,
    pub title: Message,
}

/// A field that a column of a list can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutField {
    pub key: String,
    pub label: Message,
    /// The units it can have, the usual one not marked; empty if it has none.
    pub units: Vec<&'static str>,
    /// Whether decimals mean something for it.
    pub is_number: bool,
}

/// A column of a list as it is set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutColumn {
    pub field: String,
    /// Empty: the usual one.
    pub unit: &'static str,
    pub decimals: Option<u8>,
    /// Empty: the usual one.
    pub heading: String,
}

/// How a list is made up, with its texts as the command `list.layout` takes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutView {
    pub id: String,
    pub name: Message,
    pub is_own: bool,
    pub columns: Vec<LayoutColumn>,
    pub sort: String,
    pub subtotals: String,
    pub only_names: String,
    pub only_groups: String,
    pub only_materials: String,
    pub only_sections: Vec<&'static str>,
    pub merge: bool,
    pub total: bool,
}

/// A list of the parts, ready to show. Its rows lead back to the elements.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListView {
    pub columns: Vec<ListColumn>,
    pub rows: Vec<ListRow>,
    /// One cell per column, or empty if the list has no totals.
    pub totals: Vec<Cell>,
    /// What there is to say about the list, the same as when it is written to a file.
    pub notes: Vec<Message>,
}

/// What somebody chose for a cutting plan, as `list.cutting` and `list.boards` take it; what says nothing takes the usual.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CuttingChoice {
    /// Of panels from whole boards, not of timbers from bars.
    pub boards: bool,
    /// Like `6000 5x13000`, for boards like `2500x1250 5x2800x1250`.
    pub stock: Option<String>,
    pub kerf: Option<f64>,
    /// Trimmed off at the start of a bar, and at its end if that one says nothing.
    pub trim: Option<f64>,
    pub trim_end: Option<f64>,
}

impl CuttingChoice {
    /// The command that takes it.
    pub fn command(&self) -> &'static str {
        if self.boards {
            "list.boards"
        } else {
            "list.cutting"
        }
    }

    /// What it says, by the names of the parameters.
    pub fn values(&self) -> [(&'static str, Option<Value>); 4] {
        [
            ("stock", self.stock.clone().map(Value::from)),
            ("kerf", self.kerf.map(Value::from)),
            ("trim", self.trim.map(Value::from)),
            ("trim_end", self.trim_end.map(Value::from)),
        ]
    }

    /// Only this value of this command. None if it is no plan.
    pub fn only(command: &str, name: &str, value: &Value) -> Option<Self> {
        let boards = match command {
            "list.boards" => true,
            "list.cutting" => false,
            _ => return None,
        };
        let number = |own: &str| value.as_f64().filter(|_| own == name);
        let stock = value.as_str().filter(|_| name == "stock");
        Some(Self {
            boards,
            stock: stock.map(str::to_owned),
            kerf: number("kerf"),
            trim: number("trim"),
            trim_end: number("trim_end"),
        })
    }
}

/// What `list.insulation` has a row for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum InsulationBy {
    /// Each material and thickness.
    #[default]
    Material,
    /// The same in each element.
    Element,
    /// Each size of the pieces between the timbers.
    Bay,
}

impl InsulationBy {
    pub const ALL: [Self; 3] = [Self::Material, Self::Element, Self::Bay];

    /// As the command takes it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Material => "material",
            Self::Element => "element",
            Self::Bay => "bay",
        }
    }
}

/// How the insulation and the membranes are reckoned, as `list.insulation` takes it. What says nothing takes the usual.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct InsulationChoice {
    pub by: InsulationBy,
    /// How wide a roll of membrane is where its material does not say it.
    pub roll: Option<f64>,
    pub overlap: Option<f64>,
    /// So much larger the pieces between the timbers are cut, each way.
    pub oversize: Option<f64>,
    /// In per cent.
    pub waste: Option<f64>,
}

/// The parts that a list begins with, as they are at the moment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Among {
    #[default]
    All,
    Visible,
    Selected,
}

/// The parts that a list is about, and whether it is divided by elements; what says nothing takes them all.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PartFilter<'a> {
    /// A pattern for the group, in which `*` stands for any text.
    pub group: Option<&'a str>,
    /// The name of a storey.
    pub storey: Option<&'a str>,
    /// The name of a saved view: only the parts that it shows.
    pub view: Option<&'a str>,
    /// Of all parts, of those that are not hidden now, or of the chosen ones.
    pub among: Among,
    /// The rows of each element of a wall, a floor or a roof stand together, with its number, name and sums.
    pub by_element: bool,
    /// The same for the assemblies. With both, the assemblies stand within the elements.
    pub by_assembly: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListColumn {
    pub key: String,
    pub label: Message,
    /// For example `mm`, or empty.
    pub unit: String,
    /// Holds numbers, which stand at the right.
    pub numeric: bool,
    /// Somebody chose how many decimals it has.
    pub has_own_decimals: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListRow {
    pub cells: Vec<Cell>,
    /// The elements this row stands for.
    pub elements: Vec<u64>,
    /// The sum of the rows above it that belong together.
    pub is_subtotal: bool,
    /// Its number is the next free one, for this list only: the parts have none yet.
    pub is_number_proposed: bool,
}

/// A table ready to show or export, for example the list of assemblies.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
    /// One cell per column, or empty if the list has no totals.
    pub totals: Vec<Cell>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Column {
    /// Stable key for exports and settings.
    pub key: &'static str,
    pub label: Text,
    /// For example `mm`, or empty.
    pub unit: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    Integer(i64),
    /// Shown with this many decimals; the value itself is not rounded.
    Number {
        value: f64,
        decimals: u8,
    },
}

/// The parts that a user keeps for all drawings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatalogView {
    /// Where they are; none if no folder is chosen.
    pub folder: Option<String>,
    /// In the order of groups and names.
    pub parts: Vec<CatalogPartView>,
    /// Other files offered, by kind and stem.
    pub entries: Vec<(&'static str, String)>,
    /// Why the folder cannot be read, or that there are more parts than are listed.
    pub trouble: Option<Message>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatalogPartView {
    /// What commands call it: `Group/Name`.
    pub part: String,
    /// Groups in groups are parted by `/`; empty at the top.
    pub group: String,
    pub name: String,
    /// The file of its picture, if there is one that is not older than the part.
    pub picture: Option<std::path::PathBuf>,
    /// Another number after every change of the picture.
    pub stamp: u64,
}
