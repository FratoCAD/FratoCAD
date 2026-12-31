//! Which areas the window has, on which side each one lies, how large it is and what it holds.
//! All of this is data. The window draws whatever stands here, so another arrangement needs no code.

use egui::{Rect, Vec2};
use frato_command::{CommandGroup, CommandSpec, Text};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::{fit::within, input, texts, theme::size, window};

/// The arrangement of the window. Areas are cut from its edge in this order: the first one reaches
/// from corner to corner, the last one lies next to the viewport, which gets the rest.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Layout {
    pub areas: Vec<Area>,
}

impl<'de> Deserialize<'de> for Layout {
    /// A damaged file must not keep the window from opening. What cannot be read is replaced by the
    /// same area of the default arrangement.
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        let areas = match Value::deserialize(source)? {
            Value::Array(areas) => areas,
            _ => Vec::new(),
        };
        let readable = areas
            .into_iter()
            .filter_map(|area| serde_json::from_value(area).ok());
        let areas = readable.collect();
        Ok(Self { areas }.repaired())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub content: Content,
    pub side: Side,
    /// Width on the left and right, height at the top and bottom, in points. In a shared column
    /// the width of its uppermost area counts.
    pub size: f32,
    pub visible: bool,
    /// On the left and right: shares the column of the area before it on the same side and lies
    /// below it, instead of making a column of its own.
    #[serde(default)]
    pub below: bool,
    /// Height in a shared column, in points; 0 stands for as high as its content. The lowest area
    /// gets what is left.
    #[serde(default)]
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Content {
    /// The file's name, some commands as icons, and the switches of the window.
    Title {
        commands: Vec<String>,
    },
    /// Name, material and cross section for new elements.
    Defaults,
    /// Commands by group. There may be several of these areas.
    Tools {
        groups: Vec<ToolGroup>,
    },
    CommandBar,
    Inspector,
    /// The element list and the part list.
    Lists,
    Status,
}

/// What somebody works at. A column with tools for several of these shows one at a time, so that all
/// its commands stay in sight.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkArea {
    #[default]
    Design,
    Connect,
    /// Constructions such as walls and roofs, and assemblies of parts.
    Parts,
    /// Numbers, checks, lists and sheets.
    Evaluate,
    /// Files of other programs.
    Exchange,
}

impl WorkArea {
    pub const ALL: [Self; 5] = [
        Self::Design,
        Self::Connect,
        Self::Parts,
        Self::Evaluate,
        Self::Exchange,
    ];

    /// The command of the window that goes there.
    pub(crate) fn command(self) -> &'static str {
        match self {
            Self::Design => "window.design",
            Self::Connect => "window.connect",
            Self::Parts => "window.parts",
            Self::Evaluate => "window.evaluate",
            Self::Exchange => "window.exchange",
        }
    }

    pub(crate) fn of_command(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|area| area.command() == id)
    }

    pub(crate) fn title(self) -> Text {
        match self {
            Self::Design => Text::new("Design", "Konstruieren"),
            Self::Connect => Text::new("Connect", "Verbinden"),
            Self::Parts => Text::new("Building", "Bauteile"),
            Self::Evaluate => Text::new("Evaluate", "Auswerten"),
            Self::Exchange => Text::new("Exchange", "Austauschen"),
        }
    }
}

/// What the buttons of the tools show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Buttons {
    /// Pictures with their words, as far as there is room.
    #[default]
    Both,
    Words,
    Pictures,
}

/// Commands that begin like this switch what the pointer snaps to. They stand in the status line.
pub(crate) const SNAPS: &str = "snap.";

/// The tools in the order of the work. Every command stands in one group, and a few that people look
/// for in two places in another one [as well](ToolGroup::also).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolGroup {
    File,
    /// Undo and redo.
    Edit,
    /// Where one looks from and how: commands of the caller that start with `view.`.
    View,
    /// The ways to show the model, one command for each.
    Display,
    /// Cutting the model open to look inside: `view.section` and what begins like it.
    Section,
    /// The plane to work on, and measuring: `view.plane_…`, `plane.` and `view.measure`.
    Plane,
    /// Hiding and showing.
    Show,
    /// Views kept under a name.
    KeptView,
    /// Choosing the elements to work on, and which of them stay together.
    Select,
    Create,
    /// Copy, move, turn, divide and mirror.
    Move,
    /// Copying and pasting as in every program.
    Clipboard,
    Change,
    /// Cutting apart and joining into one, by a plane or by another element.
    Cut,
    /// Lines, points and grids to construct with.
    Aid,
    Joint,
    /// Bores, bolts, screws and plates.
    Fastener,
    Preset,
    Wall,
    /// How walls are built at their corners, openings and plates.
    Detail,
    /// Windows and house doors in walls.
    Window,
    Roof,
    Floor,
    Stair,
    /// What is for all constructions alike, and those of a kind that has no group of its own.
    Building,
    Assembly,
    /// Commands that start with `group.`.
    Group,
    /// What somebody prints, orders or sends most often.
    Output,
    Number,
    Check,
    List,
    /// Drawings on paper.
    Sheet,
    /// The folder with parts that are used again and again.
    Catalog,
    Import,
    /// Plans that were read in and lie under the model.
    Plan,
    Export,
}

impl ToolGroup {
    /// Where a command stands. New commands of the session find a place by the first half of their
    /// id or by their own group. The window's commands have their switches in the title.
    pub(crate) fn of(spec: &CommandSpec) -> Option<Self> {
        let (family, action) = spec.id.split_once('.').unwrap_or((spec.id, ""));
        Some(match (family, action) {
            _ if window::shows(spec.id) => Self::Show,
            _ if spec.id == window::ATTRIBUTES => Self::Select,
            _ if spec.id.starts_with(SNAPS) => return None,
            ("clipboard", _) => Self::Clipboard,
            ("list", "export") | ("sheet", "part" | "plans") | ("drawing", "new") => Self::Output,
            ("catalog", "save" | "insert") | ("file", "insert") => Self::Move,
            ("catalog", _) => Self::Catalog,
            // The window has a command of its own for each way of showing.
            // Those about the program itself stand in the title and in the settings.
            ("window" | "agents" | "settings" | "help", _) | ("edit", "show") => return None,
            // Three more pictures of the same would hide the others. They have keys.
            ("view", _) if action.starts_with("along") => return None,
            // A right click on its tab has it.
            ("view", "rename") => return None,
            ("view", "save" | "save_each" | "restore" | "delete") => Self::KeptView,
            ("view", "wireframe" | "hidden_lines" | "colour" | "material") => Self::Display,
            // It goes round the ones above, which have a button each.
            ("view", "display") => return None,
            ("view", _) if action.starts_with("section") => Self::Section,
            ("view", _) if action.starts_with("plane") => Self::Plane,
            ("view", "measure") | ("plane" | "measure", _) => Self::Plane,
            ("view", _) => Self::View,
            ("edit", "select" | "select_like" | "join" | "separate" | "join_mode")
            | ("assembly", "select") => Self::Select,
            ("edit", "undo" | "redo") => Self::Edit,
            (
                "modify",
                "move" | "copy" | "transfer" | "rotate" | "roll" | "align" | "divide" | "mirror",
            ) => Self::Move,
            ("modify", "split" | "cut_up" | "merge")
            | (
                "joint",
                "end_cut" | "trim" | "plane_cut" | "notch" | "recess" | "chamfer" | "head"
                | "edge_profile",
            ) => Self::Cut,
            ("aid", _) => Self::Aid,
            ("plan", _) => Self::Plan,
            ("joint", "drill") | ("fastener", _) => Self::Fastener,
            ("preset", _) => Self::Preset,
            ("beam" | "panel", _) => Self::Create,
            ("wall" | "timberwall" | "opening" | "survey", _) => Self::Wall,
            ("detail", _) | ("file", "export_details" | "import_details") => Self::Detail,
            ("windows", _) => Self::Window,
            // One more group would cost the others their words in a low window.
            ("roof" | "dormer" | "canopy", _) => Self::Roof,
            ("floor", _) => Self::Floor,
            ("stair" | "railing", _) => Self::Stair,
            ("construction" | "building" | "storey" | "sheathing", _) => Self::Building,
            _ if input::kind_of(spec).is_some() => Self::Building,
            ("assembly", _) => Self::Assembly,
            ("group", _) => Self::Group,
            ("model", _) | ("list", "check") => Self::Check,
            ("list", "number" | "assign") => Self::Number,
            // It says for the list for energy advice what the drawing does not.
            ("envelope" | "energy", _) => Self::List,
            // Names and own fields say how parts appear in lists; they go with the lists.
            ("name" | "field", _) => Self::List,
            // The dialog behind the others has all of these.
            ("project", "change_delete")
            | ("sheet", "logo" | "logo_delete" | "setup" | "title_delete" | "titles")
            | ("file", "export_titles" | "import_titles") => return None,
            // The bar over an open plan has them.
            ("drawing", "arrange" | "measure" | "view_add" | "view_delete" | "view_edit") => {
                return None;
            }
            // The properties of what is chosen on a plan have all of it.
            ("drawing", "set" | "group" | "copy_things" | "order" | "symbol_save") => return None,
            // The bar beside an open plan.
            ("drawing", _) if crate::drawing::is_drawn(spec.id) => return None,
            ("sheet" | "project" | "drawing", _) => Self::Sheet,
            ("file", "new" | "open" | "save") => Self::File,
            ("file", _) if action.starts_with("import") => Self::Import,
            _ => match spec.group {
                CommandGroup::Create => Self::Building,
                CommandGroup::Edit | CommandGroup::Modify => Self::Change,
                CommandGroup::Joint => Self::Joint,
                CommandGroup::List => Self::List,
                CommandGroup::File => Self::Export,
            },
        })
    }

    /// The second place of a command. Whoever fits a post to a rafter looks for it among the joints,
    /// whoever cuts a timber to length at another one among the cuts. A part of the catalogue is copied into the
    /// drawing, and stands beside what else there is to do with the catalogue.
    pub(crate) fn also(spec: &CommandSpec) -> Option<Self> {
        match spec.id {
            "joint.trim" => Some(Self::Joint),
            "catalog.save" | "catalog.insert" => Some(Self::Catalog),
            "file.export_btlx" => Some(Self::Output),
            _ => None,
        }
    }

    /// The command as the button of this group has it: under the name that people look for. What the program calls it goes
    /// on working where it is typed.
    pub(crate) fn named(self, spec: &CommandSpec) -> CommandSpec {
        let word = match (self, spec.id) {
            (Self::Select, window::ATTRIBUTES) => Text::new("by attribute", "nach Attribut"),
            (Self::Clipboard, "clipboard.copy") => Text::new("copy (Ctrl+C)", "kopieren (Strg+C)"),
            (Self::Clipboard, "clipboard.paste") => {
                Text::new("paste (Ctrl+V)", "einfügen (Strg+V)")
            }
            (Self::Move, "file.insert") => Text::new("insert drawing", "zeichnung einfügen"),
            (Self::Output, "list.export") => Text::new("parts list", "holzliste"),
            _ => spec.word,
        };
        CommandSpec { word, ..*spec }
    }

    /// Puts the commands of this group in the order of its buttons. The order list is the list with another form, and one
    /// looks for it by its own name.
    pub(crate) fn arrange(self, tools: &mut Vec<CommandSpec>) {
        // Deleting is never the first choice.
        tools.sort_by_key(|spec| spec.id == "edit.delete");
        if self == Self::Select {
            tools.sort_by_key(|spec| match spec.id {
                "edit.select" => 0,
                "edit.select_like" => 1,
                window::ATTRIBUTES => 2,
                _ => 3,
            });
        }
        let place = |tools: &[CommandSpec], id: &str| tools.iter().position(|spec| spec.id == id);
        if self == Self::Move
            && let Some(tip) = place(tools, "modify.roll").map(|at| tools.remove(at))
        {
            let turn = place(tools, "modify.rotate").map_or(tools.len(), |at| at + 1);
            tools.insert(turn, tip);
        }
        if self == Self::Change
            && let Some(reach) = place(tools, "modify.reach").map(|at| tools.remove(at))
        {
            let after_length = place(tools, "modify.length").map_or(tools.len(), |at| at + 1);
            tools.insert(after_length, reach);
        }
        if self == Self::Output
            && let Some(at) = place(tools, "list.export")
            && let Some(list) = tools.get(at)
        {
            let order = CommandSpec {
                word: Text::new("order list", "bestellliste"),
                label: Text::new("Order list", "Bestellliste"),
                ..*list
            };
            tools.insert(at + 1, order);
        }
    }

    /// Which of these commands nobody needs every day. Without room for all of them they stand behind
    /// "more", so that the others keep their words.
    pub(crate) fn is_rare(self, id: &str) -> bool {
        let Some((family, action)) = id.split_once('.') else {
            return false;
        };
        match family {
            _ if self == Self::Output => false,
            // At the catalogue they stand in the open.
            "catalog" if self == Self::Move => true,
            "sheet" => !matches!(action, "ground_plan" | "plan" | "permit"),
            "drawing" => action != "list",
            "project" => action != "data",
            "view" => matches!(
                action,
                "back"
                    | "left"
                    | "bottom"
                    | "stand"
                    | "walk_on"
                    | "walk_back"
                    | "look_left"
                    | "look_right"
                    | "zoom"
                    | "look_before"
                    | "look_after"
                    | "near"
                    | "turn"
                    | "face"
                    | "mouse"
                    | "look"
                    | "paper"
                    | "fasteners"
                    | "labels"
                    | "sheathing"
                    | "section_box"
                    | "section_in"
                    | "section_out"
                    | "section_turn"
                    | "section_axis"
                    | "section_slab"
                    | "plane_view"
                    | "plane_points"
                    | "save_each"
                    | "delete"
            ),
            "window" => matches!(action, "show_before" | "show_after"),
            "edit" => matches!(
                action,
                "join" | "separate" | "join_mode" | "attributes" | "inherit"
            ),
            "panel" => matches!(action, "outline" | "rectangle"),
            "material" | "name" | "field" | "element" | "envelope" | "energy" | "building" => true,
            "joint" => matches!(
                action,
                "plane_cut"
                    | "notch"
                    | "recess"
                    | "head"
                    | "chamfer"
                    | "edge_profile"
                    | "ridge"
                    | "dovetail"
                    | "edit"
            ),
            // Width and height stand among the properties as well.
            "modify" => matches!(
                action,
                "merge" | "transfer" | "cut_up" | "convert" | "axes" | "profile" | "section"
            ),
            "beam" => action == "steel",
            "aid" => matches!(
                action,
                "point" | "rectangle" | "timber" | "delete" | "clear"
            ),
            "preset" => action == "delete",
            "wall" => !matches!(action, "create" | "opening" | "frame"),
            "timberwall" => action != "create",
            "detail" => action != "choose",
            "windows" => action != "create",
            "roof" => !matches!(action, "create" | "frame" | "dormer" | "opening"),
            "floor" => !matches!(action, "create" | "frame" | "opening"),
            "stair" | "canopy" => action != "create",
            "construction" | "railing" | "sheathing" => true,
            "assembly" => !matches!(action, "create" | "add"),
            "list" => matches!(
                action,
                "u_value"
                    | "envelope"
                    | "energy"
                    | "windows"
                    | "roof"
                    | "insulation"
                    | "layout"
                    | "sheathing_fasteners"
                    | "assemblies"
                    | "layouts"
                    | "layout_delete"
            ),
            "catalog" => !matches!(action, "save" | "insert"),
            "plan" => matches!(action, "edit" | "outline"),
            "file" => ["_materials", "_details", "_layouts", "_presets", "_names"]
                .iter()
                .any(|end| action.ends_with(end)),
            _ => false,
        }
    }

    /// Whether the rare ones stay behind "more" even where there is room: seven pictures of details that
    /// look alike help nobody.
    pub(crate) fn is_always_short(self) -> bool {
        self == Self::Detail
    }

    /// Where these tools are at hand. Without an area they always are.
    pub(crate) fn area(self) -> Option<WorkArea> {
        Some(match self {
            Self::File
            | Self::Edit
            | Self::View
            | Self::Display
            | Self::Section
            | Self::Plane
            | Self::Show
            | Self::KeptView
            | Self::Select => return None,
            Self::Create | Self::Move | Self::Clipboard | Self::Change | Self::Cut | Self::Aid => {
                WorkArea::Design
            }
            Self::Joint | Self::Fastener | Self::Preset => WorkArea::Connect,
            Self::Wall
            | Self::Detail
            | Self::Window
            | Self::Roof
            | Self::Floor
            | Self::Stair
            | Self::Building
            | Self::Assembly
            | Self::Group => WorkArea::Parts,
            Self::Output | Self::Number | Self::Check | Self::List | Self::Sheet => {
                WorkArea::Evaluate
            }
            Self::Catalog | Self::Import | Self::Plan | Self::Export => WorkArea::Exchange,
        })
    }

    pub(crate) fn title(self) -> Text {
        match self {
            Self::File => Text::new("File", "Datei"),
            Self::Edit => Text::new("Edit", "Bearbeiten"),
            Self::View => Text::new("View", "Sicht"),
            Self::Display => Text::new("Show as", "Darstellung"),
            Self::Section => Text::new("Section", "Schnitt"),
            Self::Plane => Text::new("Plane, measure", "Ebene, messen"),
            Self::Show => Text::new("Show and hide", "Zeigen"),
            Self::KeptView => Text::new("Saved views", "Ansichten"),
            Self::Select => Text::new("Select", "Auswählen"),
            Self::Create => Text::new("Create", "Erzeugen"),
            Self::Move => Text::new("Copy and move", "Kopieren und verschieben"),
            Self::Clipboard => Text::new("Clipboard", "Zwischenablage"),
            Self::Change => Text::new("Change", "Ändern"),
            Self::Cut => Text::new("Cut", "Schneiden"),
            Self::Aid => Text::new("Aids", "Hilfen"),
            Self::Joint => Text::new("Joints", "Verbindungen"),
            Self::Fastener => Text::new("Bores and fasteners", "Bohren und verschrauben"),
            Self::Preset => Text::new("Presets", "Vorgaben"),
            Self::Wall => Text::new("Wall", "Wand"),
            Self::Detail => Text::new("Details", "Details"),
            Self::Window => Text::new("Window", "Fenster"),
            Self::Roof => Text::new("Roof", "Dach"),
            Self::Floor => Text::new("Floor", "Decke"),
            Self::Stair => Text::new("Stair", "Treppe"),
            Self::Building => texts::CONSTRUCTIONS,
            Self::Assembly => Text::new("Assemblies", "Baugruppen"),
            Self::Group => Text::new("Groups", "Gruppen"),
            Self::Output => Text::new("Hand out", "Ausgeben"),
            Self::Number => Text::new("Numbers", "Nummern"),
            Self::Check => Text::new("Check", "Prüfen"),
            Self::List => Text::new("Lists", "Listen"),
            Self::Sheet => Text::new("Sheets", "Zeichnungen"),
            Self::Catalog => texts::CATALOG,
            Self::Import => Text::new("Read in", "Einlesen"),
            Self::Plan => Text::new("Plan under the model", "Plan unter dem Modell"),
            Self::Export => Text::new("Write out", "Ausgeben"),
        }
    }
}

impl Side {
    pub const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Top, Self::Bottom];

    /// Whether an area on this side is a column rather than a strip.
    pub fn is_column(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    pub(crate) fn title(self) -> Text {
        match self {
            Self::Left => Text::new("Left", "Links"),
            Self::Right => Text::new("Right", "Rechts"),
            Self::Top => Text::new("Top", "Oben"),
            Self::Bottom => Text::new("Bottom", "Unten"),
        }
    }
}

/// The viewport keeps at least this much, as long as the areas can give way.
const LEAST_VIEWPORT: Vec2 = Vec2::new(500.0, 170.0);
/// Below this, lists and properties disappear until the window is larger again.
const TINY_VIEWPORT: Vec2 = Vec2::new(240.0, 100.0);
/// No area in a shared column gets lower than this by hand.
const LEAST_HEIGHT: f32 = 90.0;
/// What an area that is as high as its content leaves to those below it, if the window is not too
/// low.
const LEFT_BELOW: f32 = 216.0;
/// From this width of the window on, the views have room for two columns of words, unless somebody has
/// dragged them to a width of their own.
const ROOMY_WINDOW: f32 = 1700.0;

impl Content {
    pub fn tools(groups: &[ToolGroup]) -> Self {
        Self::Tools {
            groups: groups.to_vec(),
        }
    }

    /// Where this area can lie. Lines of text need the width of the window.
    pub fn sides(&self) -> &'static [Side] {
        match self {
            Self::Title { .. } | Self::Defaults | Self::CommandBar | Self::Status => {
                &[Side::Top, Side::Bottom]
            }
            Self::Tools { .. } | Self::Inspector | Self::Lists => &Side::ALL,
        }
    }

    /// The command bar stays: without it, no command could ask for its values.
    pub fn can_hide(&self) -> bool {
        !matches!(self, Self::CommandBar)
    }

    /// Smallest, usual and largest size on this side.
    pub fn sizes(&self, side: Side) -> [f32; 3] {
        match (self, side.is_column()) {
            (Self::Title { .. }, _) => [size::TITLE; 3],
            (Self::Defaults, _) => [size::DEFAULTS; 3],
            (Self::CommandBar, _) => [size::RULE + size::INPUT; 3],
            (Self::Status, _) => [size::STATUS; 3],
            (Self::Tools { .. }, true) => [size::RAIL_NARROW, size::RAIL_WIDE, 560.0],
            (Self::Tools { .. }, false) => [size::STRIP; 3],
            (Self::Inspector, true) => [230.0, size::INSPECTOR, 560.0],
            (Self::Inspector, false) => [130.0, 210.0, 420.0],
            (Self::Lists, true) => [240.0, 380.0, 800.0],
            // Five rows of a list have room between its buttons and its sums.
            (Self::Lists, false) => [100.0, 300.0, 640.0],
        }
    }

    /// Which areas give way first when the window is small.
    fn gives_way(&self) -> u8 {
        match self {
            Self::Tools { .. } => 0,
            Self::Lists => 1,
            Self::Inspector => 2,
            Self::Title { .. } | Self::Defaults | Self::CommandBar | Self::Status => 3,
        }
    }

    fn is_same_area(&self, other: &Self) -> bool {
        !matches!(self, Self::Tools { .. })
            && std::mem::discriminant(self) == std::mem::discriminant(other)
    }

    pub(crate) fn title(&self) -> Text {
        match self {
            Self::Title { .. } => Text::new("Title", "Titel"),
            Self::Defaults => texts::NEW_ELEMENTS,
            Self::Tools { groups } => match groups.as_slice() {
                [only] => only.title(),
                [ToolGroup::View, ..] => ToolGroup::View.title(),
                _ => Text::new("Tools", "Werkzeuge"),
            },
            Self::CommandBar => Text::new("Command bar", "Befehlszeile"),
            Self::Inspector => Text::new("Properties", "Eigenschaften"),
            Self::Lists => Text::new("Lists", "Listen"),
            Self::Status => Text::new("Status line", "Statuszeile"),
        }
    }
}

impl Area {
    pub fn new(content: Content, side: Side) -> Self {
        let [_, size, _] = content.sizes(side);
        Self {
            content,
            side,
            size,
            visible: true,
            below: false,
            height: 0.0,
        }
    }

    /// Moves the area to another side, where it starts on its own and with its usual size.
    pub fn put(&mut self, side: Side) {
        if side != self.side && self.content.sides().contains(&side) {
            let turns = side.is_column() != self.side.is_column();
            self.side = side;
            self.below = false;
            if turns {
                [_, self.size, _] = self.content.sizes(side);
            }
        }
    }

    fn size_in(&self, window: Rect) -> f32 {
        let is_views =
            matches!(&self.content, Content::Tools { groups } if groups.contains(&ToolGroup::View));
        let is_untouched = self.side.is_column() && self.size == size::VIEWS;
        if is_views && is_untouched && window.width() >= ROOMY_WINDOW {
            size::VIEWS_WIDE
        } else {
            self.size
        }
    }

    pub(crate) fn resize(&mut self, size: f32) {
        let [least, usual, most] = self.content.sizes(self.side);
        self.size = if size.is_finite() {
            within(size, least, most)
        } else {
            usual
        };
    }
}

impl Default for Layout {
    /// `docs/specs/workflows.md`, section 2.8: seeing on the left, doing on the right with the
    /// properties below it, questions at the bottom.
    fn default() -> Self {
        let quick = [
            "file.new",
            "file.open",
            "file.save",
            "edit.undo",
            "edit.redo",
        ];
        let title = Content::Title {
            commands: quick.map(str::to_owned).to_vec(),
        };
        let tools = Content::tools(&[
            ToolGroup::Create,
            ToolGroup::Move,
            ToolGroup::Clipboard,
            ToolGroup::Change,
            ToolGroup::Cut,
            ToolGroup::Aid,
            ToolGroup::Joint,
            ToolGroup::Fastener,
            ToolGroup::Preset,
            ToolGroup::Wall,
            ToolGroup::Detail,
            ToolGroup::Window,
            ToolGroup::Roof,
            ToolGroup::Floor,
            ToolGroup::Stair,
            ToolGroup::Building,
            ToolGroup::Assembly,
            ToolGroup::Group,
            ToolGroup::Output,
            ToolGroup::Number,
            ToolGroup::Check,
            ToolGroup::List,
            ToolGroup::Sheet,
            ToolGroup::Catalog,
            ToolGroup::Import,
            ToolGroup::Plan,
            ToolGroup::Export,
        ]);
        let views = Content::tools(&[
            ToolGroup::View,
            ToolGroup::Display,
            ToolGroup::Section,
            ToolGroup::Plane,
            ToolGroup::Show,
            ToolGroup::KeptView,
            ToolGroup::Select,
        ]);
        Self {
            areas: vec![
                Area::new(title, Side::Top),
                Area::new(Content::Defaults, Side::Top),
                Area::new(Content::Status, Side::Bottom),
                Area::new(Content::CommandBar, Side::Bottom),
                Area {
                    size: size::INSPECTOR,
                    ..Area::new(tools, Side::Right)
                },
                Area {
                    below: true,
                    ..Area::new(Content::Inspector, Side::Right)
                },
                Area {
                    size: size::VIEWS,
                    ..Area::new(views, Side::Left)
                },
                Area {
                    visible: false,
                    ..Area::new(Content::Lists, Side::Bottom)
                },
            ],
        }
    }
}

/// The areas as rectangles.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Split {
    /// By index into [`Layout::areas`]; hidden ones are missing.
    pub areas: Vec<(usize, Rect)>,
    pub edges: Vec<Edge>,
    pub viewport: Rect,
}

/// The inner border of a strip or a column, or the border between two areas of one column.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Edge {
    /// The area whose size changes when the edge is dragged.
    pub area: usize,
    pub rect: Rect,
    /// Which side of the window, or of the column, `rect` lies on.
    pub side: Side,
    /// Between two areas of one column: the height changes, not the width.
    pub inside: bool,
    /// Smallest and largest size.
    pub range: [f32; 2],
}

/// What is cut from the window in one go: a strip, or a column with one or more areas.
struct Cut {
    side: Side,
    members: Vec<usize>,
    size: f32,
    least: f32,
    gives_way: u8,
}

impl Layout {
    /// Makes a layout from a file safe to use: no area twice, none missing, every one on a side
    /// where it works and in a size that can be seen.
    pub fn repaired(mut self) -> Self {
        let mut areas: Vec<Area> = Vec::new();
        for mut area in self.areas.drain(..) {
            let is_empty = matches!(&area.content, Content::Tools { groups } if groups.is_empty());
            let is_there = areas
                .iter()
                .any(|other| other.content.is_same_area(&area.content));
            if is_empty || is_there {
                continue;
            }
            if !area.content.sides().contains(&area.side) {
                area.side = Side::Bottom;
            }
            area.visible |= !area.content.can_hide();
            let size = area.size;
            area.resize(size);
            area.height = if area.height.is_finite() && area.height > 0.0 {
                within(area.height, LEAST_HEIGHT, 4000.0)
            } else {
                0.0
            };
            areas.push(area);
        }
        for (index, usual) in Self::default().areas.into_iter().enumerate() {
            let is_there = areas
                .iter()
                .any(|area| match (&area.content, &usual.content) {
                    (Content::Tools { groups }, Content::Tools { groups: usual }) => {
                        usual.iter().any(|group| groups.contains(group))
                    }
                    (area, usual) => area.is_same_area(usual),
                });
            if !is_there {
                areas.insert(index.min(areas.len()), usual);
            } else if let Content::Tools { groups } = &usual.content {
                add_missing(&mut areas, groups);
            }
        }
        Self { areas }
    }

    /// The area before this one in the same place, which this one could share a column with.
    pub(crate) fn column_mate(&self, index: usize) -> Option<usize> {
        let side = self.areas.get(index)?.side;
        let before = self.areas.get(..index)?;
        let mate = before.iter().rposition(|area| area.side == side);
        mate.filter(|_| side.is_column())
    }

    /// Exchanges two areas. In a shared column the lower one becomes the upper one.
    pub(crate) fn swap(&mut self, one: usize, other: usize) {
        let (low, high) = (one.min(other), one.max(other));
        if low == high || high >= self.areas.len() {
            return;
        }
        self.areas.swap(low, high);
        let (before, after) = self.areas.split_at_mut(high);
        if let (Some(first), Some(second)) = (before.get_mut(low), after.first_mut())
            && first.side == second.side
        {
            std::mem::swap(&mut first.below, &mut second.below);
        }
    }

    pub fn is_visible(&self, content: &Content) -> bool {
        self.areas
            .iter()
            .any(|area| area.visible && area.content.is_same_area(content))
    }

    pub fn show(&mut self, content: &Content) {
        if !self.is_visible(content) {
            self.toggle(content);
        }
    }

    pub fn toggle(&mut self, content: &Content) {
        for area in &mut self.areas {
            if area.content.is_same_area(content) {
                area.visible = !area.visible || !area.content.can_hide();
            }
        }
    }

    /// The area as it is delivered, for its size.
    pub(crate) fn usual(content: &Content, side: Side) -> Area {
        let mut areas = Self::default().areas.into_iter();
        areas
            .find(|area| area.content == *content && area.side == side)
            .unwrap_or_else(|| Area::new(content.clone(), side))
    }

    pub(crate) fn side_of(&self, content: &Content) -> Option<Side> {
        self.areas
            .iter()
            .find(|area| area.content.is_same_area(content))
            .map(|area| area.side)
    }

    /// Cuts the window into its areas. Those for which `has_content` is false take no room.
    /// `content_height` says how high the content of an area wants to be, by index, when it can have the
    /// height it is given.
    pub(crate) fn split(
        &self,
        window: Rect,
        has_content: impl Fn(&Content) -> bool,
        content_height: impl Fn(usize, f32) -> f32,
    ) -> Split {
        let mut shown: Vec<(usize, &Area)> = self
            .areas
            .iter()
            .enumerate()
            .filter(|(_, area)| area.visible && has_content(&area.content))
            .collect();
        let across = |is_column: bool| {
            if is_column {
                (window.width(), LEAST_VIEWPORT.x, TINY_VIEWPORT.x)
            } else {
                (window.height(), LEAST_VIEWPORT.y, TINY_VIEWPORT.y)
            }
        };
        for is_column in [true, false] {
            let (total, _, tiny) = across(is_column);
            for turn in 1..=2 {
                let cuts = cuts(&shown, window);
                let least: f32 = of_direction(&cuts, is_column).map(|cut| cut.least).sum();
                if least + tiny > total {
                    shown.retain(|(_, area)| {
                        area.side.is_column() != is_column || area.content.gives_way() != turn
                    });
                }
            }
        }
        let mut cuts = cuts(&shown, window);
        for is_column in [true, false] {
            let (total, roomy, _) = across(is_column);
            let used: f32 = of_direction(&cuts, is_column).map(|cut| cut.size).sum();
            let mut short = used + roomy - total;
            for turn in 0..=2 {
                for cut in &mut cuts {
                    if short > 0.0 && cut.side.is_column() == is_column && cut.gives_way == turn {
                        let given = short.min(cut.size - cut.least);
                        cut.size -= given;
                        short -= given;
                    }
                }
            }
        }
        let mut rest = window;
        let mut split = Split {
            areas: Vec::new(),
            edges: Vec::new(),
            viewport: window,
        };
        for cut in &cuts {
            let place = cut_off(&mut rest, cut.side, cut.size);
            self.share(cut, place, &content_height, &mut split);
        }
        split.viewport = rest;
        split
    }

    /// Divides a column among its areas from top to bottom.
    fn share(
        &self,
        cut: &Cut,
        place: Rect,
        content_height: &impl Fn(usize, f32) -> f32,
        split: &mut Split,
    ) {
        let mut rest = place;
        let mut waiting = f32::from(u8::try_from(cut.members.len()).unwrap_or(u8::MAX));
        for (order, index) in cut.members.iter().enumerate() {
            let Some(area) = self.areas.get(*index) else {
                continue;
            };
            if order == 0 {
                let [_, _, most] = area.content.sizes(cut.side);
                split.edges.push(Edge {
                    area: *index,
                    rect: place,
                    side: cut.side,
                    inside: false,
                    range: [cut.least, most.max(cut.least)],
                });
            }
            waiting -= 1.0;
            if waiting <= 0.0 {
                split.areas.push((*index, rest));
                return;
            }
            // In a low window all areas of the column get the same.
            let least = LEAST_HEIGHT.min(rest.height() / (waiting + 1.0));
            let most = rest.height() - waiting * least;
            let height = if area.height > 0.0 {
                area.height
            } else {
                let room = rest.height() - waiting * LEFT_BELOW;
                content_height(*index, room).min(room)
            };
            let rect = cut_off(&mut rest, Side::Top, within(height, least, most));
            split.areas.push((*index, rect));
            split.edges.push(Edge {
                area: *index,
                rect,
                side: Side::Top,
                inside: true,
                range: [least, most.max(least)],
            });
        }
    }
}

/// A file from an older version does not know all groups. Each one that is missing comes behind the
/// group that usually stands before it, so that its commands keep a button.
fn add_missing(areas: &mut [Area], usual: &[ToolGroup]) {
    let mut lists: Vec<&mut Vec<ToolGroup>> = areas
        .iter_mut()
        .filter_map(|area| match &mut area.content {
            Content::Tools { groups } => Some(groups),
            _ => None,
        })
        .collect();
    let first_known = usual
        .iter()
        .find(|group| lists.iter().any(|list| list.contains(group)));
    let Some(mut before) = first_known.copied() else {
        return;
    };
    for group in usual {
        if !lists.iter().any(|list| list.contains(group)) {
            for list in &mut lists {
                if let Some(at) = list.iter().position(|other| *other == before) {
                    list.insert(at + 1, *group);
                    break;
                }
            }
        }
        before = *group;
    }
}

fn cuts(shown: &[(usize, &Area)], window: Rect) -> Vec<Cut> {
    let mut cuts: Vec<Cut> = Vec::new();
    for (index, area) in shown {
        let [least, ..] = area.content.sizes(area.side);
        let shares = area.below && area.side.is_column();
        let column = cuts.iter_mut().rfind(|cut| shares && cut.side == area.side);
        if let Some(column) = column {
            column.members.push(*index);
            column.least = column.least.max(least);
            column.size = column.size.max(least);
            column.gives_way = column.gives_way.max(area.content.gives_way());
        } else {
            cuts.push(Cut {
                side: area.side,
                members: vec![*index],
                size: area.size_in(window).max(least),
                least,
                gives_way: area.content.gives_way(),
            });
        }
    }
    cuts
}

fn of_direction(cuts: &[Cut], is_column: bool) -> impl Iterator<Item = &Cut> {
    cuts.iter()
        .filter(move |cut| cut.side.is_column() == is_column)
}

/// Takes a piece of this size from one side.
fn cut_off(rest: &mut Rect, side: Side, size: f32) -> Rect {
    let most = if side.is_column() {
        rest.width()
    } else {
        rest.height()
    };
    let size = size.min(most).round().min(most);
    let mut place = *rest;
    match side {
        Side::Left => {
            place.max.x = rest.min.x + size;
            rest.min.x = place.max.x;
        }
        Side::Right => {
            place.min.x = rest.max.x - size;
            rest.max.x = place.min.x;
        }
        Side::Top => {
            place.max.y = rest.min.y + size;
            rest.min.y = place.max.y;
        }
        Side::Bottom => {
            place.min.y = rest.max.y - size;
            rest.max.y = place.min.y;
        }
    }
    place
}

#[cfg(test)]
mod tests {
    use egui::pos2;

    use super::*;

    #[test]
    fn reaching_a_face_is_next_to_length_even_when_rare_buttons_fold() {
        let group = ToolGroup::Change;
        let mut common: Vec<_> = frato_session::SPECS
            .iter()
            .copied()
            .filter(|spec| ToolGroup::of(spec) == Some(group) && !group.is_rare(spec.id))
            .collect();
        group.arrange(&mut common);
        assert!(common.windows(2).any(|pair| matches!(
            pair,
            [length, reach] if length.id == "modify.length" && reach.id == "modify.reach"
        )));
    }

    #[test]
    fn areas_never_overlap_and_leave_room_for_the_model() {
        let mut layout = Layout::default();
        for area in &mut layout.areas {
            area.visible = true;
        }
        for (index, side) in [(4, Side::Top), (6, Side::Right), (7, Side::Left)] {
            for (width, height) in [
                (1920.0, 1080.0),
                (853.0, 533.0),
                (640.0, 400.0),
                (90.0, 40.0),
            ] {
                let window = Rect::from_min_max(pos2(0.0, 0.0), pos2(width, height));
                let split = layout.split(window, |_| true, |_, _| 380.0);
                let covered: f32 = split.areas.iter().map(|(_, rect)| rect.area()).sum();
                let total = covered + split.viewport.area();
                assert!(
                    (total - width * height).abs() < 1.0,
                    "{width}x{height}: {total}"
                );
                assert!(split.areas.iter().all(|(_, rect)| !rect.is_negative()));
                let room = split.viewport.size();
                let is_large = width > 600.0;
                assert!(
                    !is_large || room.x >= 240.0 && room.y >= 100.0,
                    "{width}x{height}: {room}"
                );
            }
            layout.areas[index].put(side);
            layout.areas[index].below = true;
        }
    }
}
