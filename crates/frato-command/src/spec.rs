use crate::Text;

/// Everything a front end needs to offer a command.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CommandSpec {
    /// Lower case with one dot, `<area>.<action>`, for example `beam.create`.
    pub id: &'static str,
    /// The word typed in the command bar. Unique per language.
    pub word: Text,
    pub label: Text,
    /// One sentence: what it does.
    pub help: Text,
    pub group: CommandGroup,
    /// For example `Ctrl+Z`.
    pub shortcut: Option<&'static str>,
    /// In the order in which the command bar asks for them.
    pub params: &'static [ParamSpec],
}

/// What a command does with a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathAccess {
    Read,
    Write,
    /// A folder that is there, to read and write in from then on.
    Folder,
}

impl CommandSpec {
    /// File parameters are capabilities. New ones have no access until declared here.
    pub fn path_access(&self, param: &ParamSpec) -> Option<PathAccess> {
        if param.kind != ParamKind::Path || param.name != "path" {
            return None;
        }
        match self.id {
            "catalog.folder" => Some(PathAccess::Folder),
            "file.open"
            | "file.insert"
            | "file.import_step"
            | "file.import_ifc"
            | "file.import_dxf"
            | "file.import_cadwork"
            | "file.import_btlx"
            | "file.import_details"
            | "file.import_titles"
            | "file.import_materials"
            | "file.import_names"
            | "file.import_layouts"
            | "file.import_presets"
            | "drawing.picture"
            | "sheet.logo"
            | "settings.keys_load"
            | "settings.template" => Some(PathAccess::Read),
            "file.save"
            | "file.export_step"
            | "file.export_ifc"
            | "file.export_btlx"
            | "file.export_mesh"
            | "file.export_details"
            | "file.export_titles"
            | "file.export_materials"
            | "file.export_names"
            | "file.export_layouts"
            | "file.export_presets"
            | "settings.keys_save"
            | "list.export"
            | "list.cutting"
            | "list.boards"
            | "list.insulation"
            | "list.hardware"
            | "list.sheathing_fasteners"
            | "list.element_screws"
            | "list.assemblies"
            | "list.roof"
            | "list.windows"
            | "list.u_value"
            | "list.envelope"
            | "list.energy"
            | "sheet.part"
            | "sheet.plan"
            | "sheet.plans"
            | "sheet.view"
            | "sheet.ground_plan"
            | "sheet.permit"
            | "sheet.renew"
            | "load.sheets"
            | "drawing.print" => Some(PathAccess::Write),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandGroup {
    File,
    Edit,
    Create,
    Modify,
    Joint,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParamSpec {
    /// The key in the JSON parameters, lower case with underscores.
    pub name: &'static str,
    pub label: Text,
    pub kind: ParamKind,
    pub fallback: Fallback,
}

/// The kind of a parameter and how it is written in JSON.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParamKind {
    /// Number, millimetres.
    Length,
    /// Number, radians. Front ends show and read degrees.
    Angle,
    /// Whole number, at least 1.
    Count,
    /// Whole number, including zero.
    CountFromZero,
    /// Numbers of things of one kind, such as walls: one whole number, or an array of them. The same is done to each, in one
    /// step.
    Counts,
    /// Number without a unit.
    Number,
    /// Number as price lists have it. Also a string, which the session reads in its language: `1.250` is 1250 in
    /// German.
    Amount,
    Text,
    /// `true` or `false`.
    Flag,
    /// One of the keys, as a string.
    Choice(&'static [Choice]),
    /// `[x, y, z]` in the world, millimetres.
    Point,
    /// `[x, y, z]`, any length above zero.
    Direction,
    /// Element id.
    Element,
    /// Array of element ids. If left out, the selection is used.
    Elements,
    /// Joint id.
    Joint,
    /// File path as a string.
    Path,
    /// Array of `[x, y, z]` world points, millimetres: a polyline or an outline.
    Points,
    /// Array of arrays of `[x, y, z]` points: for example the holes of an outline.
    PointLists,
    /// Array of keys of the choices, each at most once.
    Choices(&'static [Choice]),
    /// Array of short strings that another command lists, such as the keys of `drawing.things`.
    Keys,
    /// A JSON object whose keys are parameters of another command, for example `joint.edit`.
    Object,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub key: &'static str,
    pub label: Text,
    /// Other words that a person may type for it.
    pub also: &'static [&'static str],
}

/// What happens when a parameter is left out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fallback {
    /// The command refuses to run.
    Required,
    /// The command has a sensible behaviour without it, described in its help.
    Optional,
    Number(f64),
    Text(&'static str),
    Flag(bool),
}
