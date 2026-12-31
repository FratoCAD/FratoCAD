//! Tools generated from the command descriptions.
//!
//! Every [`CommandSpec`] becomes one tool. The tool name is the command id with the dot written as
//! two underscores (`joint.half_lap` becomes `joint__half_lap`), which MCP clients accept and which
//! maps back without a guess. The input schema is built from the parameter descriptions.

use std::{collections::BTreeMap, sync::Arc};

use frato_command::{CommandGroup, CommandSpec, Fallback, ParamKind, ParamSpec};
use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use serde_json::{Value, json};

/// The longest tool name that common clients accept.
const MAX_NAME: usize = 64;

/// Tool name of a command id, or `None` if the id cannot be written as a safe, reversible name.
pub fn tool_name(id: &str) -> Option<String> {
    let valid = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
        && id.matches('.').count() == 1
        && !id.contains("__")
        && !id.starts_with(['.', '_'])
        && !id.ends_with(['.', '_'])
        && !id.contains("._")
        && !id.contains("_.");
    if !valid {
        return None;
    }
    let name = id.replace('.', "__");
    (name.len() <= MAX_NAME).then_some(name)
}

/// The command id of a tool name made by [`tool_name`].
pub fn command_id(name: &str) -> Option<String> {
    let (area, action) = name.split_once("__")?;
    if area.is_empty() || action.is_empty() || action.contains("__") {
        return None;
    }
    let id = format!("{area}.{action}");
    (tool_name(&id).as_deref() == Some(name)).then_some(id)
}

/// How a command should be marked for clients.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hints {
    pub read_only: bool,
    pub destructive: bool,
    pub idempotent: bool,
}

/// Classification by command id. Unknown commands count as destructive, which is the cautious
/// reading of the protocol.
pub fn hints(id: &str) -> Hints {
    let action = id.split_once('.').map_or("", |(_, action)| action);
    // `drawing.measure` puts dimensions on a plan.
    let query = !id.starts_with("catalog.")
        && id != "drawing.measure"
        && ["get", "query", "measure", "check", "info", "find"]
            .iter()
            .any(|word| action.starts_with(word));
    // These only look.
    if query
        || matches!(
            id,
            "measure.angle"
                | "material.list"
                | "list.layouts"
                | "sheet.titles"
                | "drawing.list"
                | "drawing.things"
        )
    {
        return Hints {
            read_only: true,
            destructive: false,
            idempotent: true,
        };
    }
    let (destructive, idempotent) = match id {
        // Only add new things.
        "beam.create"
        | "beam.round"
        | "beam.steel"
        | "panel.create"
        | "panel.outline"
        | "panel.rectangle"
        | "modify.copy"
        | "modify.divide"
        | "modify.transfer"
        | "file.import_btlx"
        | "file.import_ifc"
        | "file.import_cadwork"
        | "file.import_step"
        | "file.import_dxf"
        | "file.import_details"
        | "file.import_titles"
        | "project.change"
        | "file.insert"
        | "clipboard.paste"
        | "catalog.insert"
        | "file.import_layouts"
        | "joint.recess"
        | "joint.chamfer"
        | "joint.head"
        | "joint.edge_profile"
        | "joint.brace"
        | "joint.tongue"
        | "joint.pegs"
        | "joint.rebate"
        | "plan.outline"
        | "edit.redo" => (false, false),
        "assembly.create"
        | "assembly.create_by"
        | "assembly.add"
        | "edit.join"
        | "aid.line"
        | "aid.point"
        | "aid.rectangle"
        | "aid.grid"
        | "aid.timber"
        | "view.save_each"
        | "aid.dimension"
        | "wall.create"
        | "survey.outline"
        | "wall.above"
        | "roof.create"
        | "floor.create"
        | "stair.create"
        | "canopy.create"
        | "railing.create"
        | "timberwall.create"
        | "windows.create"
        | "detail.sample"
        | "drawing.new"
        | "drawing.ground_plan"
        | "drawing.keep"
        | "drawing.copy"
        | "drawing.view_add"
        | "drawing.measure"
        | "drawing.dimension"
        | "drawing.angle"
        | "drawing.diameter"
        | "drawing.level"
        | "drawing.line"
        | "drawing.shape"
        | "drawing.area"
        | "drawing.text"
        | "drawing.note"
        | "drawing.sign"
        | "drawing.picture"
        | "drawing.copy_things"
        | "drawing.symbol_put" => (false, false),
        "joint.end_cut" | "joint.plane_cut" | "joint.trim" | "joint.tenon" | "joint.step"
        | "joint.dovetail" | "joint.splice" | "joint.bridle" | "joint.half_lap"
        | "joint.birdsmouth" | "joint.ridge" | "joint.notch" | "joint.drill"
        | "fastener.create" | "fastener.crossings" | "joint.hanger" | "joint.bracket" => {
            (false, false)
        }
        // Change only what is selected or shown, never the document. Showing and selecting can step back and
        // forward through earlier views, so the same call does not always leave the same result.
        "assembly.select" | "edit.join_mode" | "view.restore" | "clipboard.copy"
        | "catalog.list" => (false, true),
        "edit.show" | "edit.select" | "edit.select_like" => (false, false),
        // The same call leaves the same result.
        "list.number" | "list.assign" | "assembly.number" => (false, true),
        "edit.attributes"
        | "edit.inherit"
        | "joint.edit"
        | "preset.save"
        | "assembly.edit"
        | "view.save"
        | "view.rename"
        | "name.set"
        | "project.data"
        | "sheet.firm"
        | "sheet.logo"
        | "sheet.setup"
        | "sheet.title"
        | "name.oversize"
        | "field.set"
        | "view.labels"
        | "view.sheathing"
        | "field.value"
        | "storey.name"
        | "house.settle"
        | "room.name"
        | "envelope.set"
        | "energy.set"
        | "building.mark"
        | "wall.edit"
        | "wall.frame"
        | "wall.divide"
        | "sheathing.fasten"
        | "wall.screws"
        | "roof.edit"
        | "roof.frame"
        | "roof.layers"
        | "roof.divide"
        | "floor.edit"
        | "floor.frame"
        | "floor.divide"
        | "stair.edit"
        | "stair.parts"
        | "canopy.edit"
        | "railing.edit"
        | "timberwall.edit"
        | "windows.edit"
        | "windows.fit"
        | "windows.outside"
        | "windows.inside"
        | "construction.reset"
        | "plan.edit"
        | "modify.section"
        | "modify.align"
        | "modify.reach"
        | "modify.profile"
        | "detail.choose"
        | "detail.save"
        | "detail.rule"
        | "detail.draw"
        | "detail.part"
        | "material.set"
        | "material.keep"
        | "file.part"
        | "catalog.put_materials"
        | "catalog.get_materials"
        | "catalog.put_details"
        | "catalog.get_details"
        | "catalog.put_presets"
        | "catalog.get_presets"
        | "catalog.put_template"
        | "catalog.save"
        | "catalog.folder"
        | "list.layout"
        | "drawing.edit"
        | "drawing.view_edit"
        | "drawing.arrange"
        | "drawing.set"
        | "drawing.group"
        | "drawing.order"
        | "drawing.symbol_save"
        | "drawing.hide"
        | "drawing.show"
        | "drawing.reset"
        | "file.import_presets"
        | "file.import_names"
        | "file.import_materials" => (true, true),
        "file.save"
        | "list.export"
        | "list.cutting"
        | "list.boards"
        | "list.insulation"
        | "list.hardware"
        | "list.sheathing_fasteners"
        | "list.element_screws"
        | "list.assemblies"
        | "list.roof"
        | "list.u_value"
        | "list.envelope"
        | "list.energy"
        | "list.windows"
        | "file.export_step"
        | "file.export_ifc"
        | "file.export_mesh"
        | "file.export_btlx"
        | "sheet.part"
        | "sheet.plan"
        | "sheet.view"
        | "sheet.plans"
        | "sheet.renew"
        | "sheet.ground_plan"
        | "sheet.permit"
        | "load.sheets"
        | "drawing.print"
        | "file.export_materials"
        | "file.export_titles"
        | "file.export_layouts"
        | "file.export_presets"
        | "file.export_names"
        | "file.export_details" => (true, true),
        // Removes, replaces or overwrites.
        "file.new" | "file.open" | "edit.delete" | "edit.undo" | "joint.delete"
        | "preset.delete" | "material.delete" | "list.layout_delete" => (true, false),
        // Moves or reshapes what exists, and anything this table does not know.
        _ => (true, false),
    };
    Hints {
        read_only: false,
        destructive,
        idempotent,
    }
}

/// The tools of one set of commands, with the way back from a name to a command.
#[derive(Debug, Clone)]
pub struct Catalog {
    tools: Vec<Tool>,
    by_name: BTreeMap<String, usize>,
    specs: Vec<CommandSpec>,
    /// Ids that could not get a tool name; reported to the caller, never fatal.
    skipped: Vec<String>,
}

impl Catalog {
    pub fn new(specs: &[CommandSpec]) -> Self {
        Self::with_settings(specs, &[])
    }

    /// `of_settings` are command and parameter of the values that the settings of the user decide when they are left
    /// out. The settings can change while an agent works, so their descriptions name no number.
    pub fn with_settings(specs: &[CommandSpec], of_settings: &[(&str, &str)]) -> Self {
        let mut tools = Vec::new();
        let mut by_name = BTreeMap::new();
        let mut kept = Vec::new();
        let mut skipped = Vec::new();
        for spec in specs {
            let Some(name) = tool_name(spec.id) else {
                skipped.push(spec.id.to_string());
                continue;
            };
            if by_name.contains_key(&name) || RESERVED.contains(&name.as_str()) {
                skipped.push(spec.id.to_string());
                continue;
            }
            by_name.insert(name.clone(), tools.len());
            tools.push(command_tool(spec, name, of_settings));
            kept.push(*spec);
        }
        Self {
            tools,
            by_name,
            specs: kept,
            skipped,
        }
    }

    pub fn tools(&self) -> &[Tool] {
        &self.tools
    }

    pub fn skipped(&self) -> &[String] {
        &self.skipped
    }

    /// The command behind a tool name or a command id.
    pub fn spec_for(&self, name_or_id: &str) -> Option<&CommandSpec> {
        let index = match self.by_name.get(name_or_id) {
            Some(index) => *index,
            None => {
                let name = tool_name(name_or_id)?;
                *self.by_name.get(&name)?
            }
        };
        self.specs.get(index)
    }

    pub fn specs(&self) -> &[CommandSpec] {
        &self.specs
    }

    /// Ids in the same area as `id`, to help an agent that guessed a name.
    pub fn similar(&self, id: &str) -> Vec<&'static str> {
        let area = id.split(['.', '_']).next().unwrap_or(id);
        self.specs
            .iter()
            .filter(|spec| spec.id.starts_with(area))
            .map(|spec| spec.id)
            .take(8)
            .collect()
    }
}

/// Names of the tools that are not commands.
pub const RESERVED: [&str; 6] = [
    "document_state",
    "list_elements",
    "list_joints",
    "part_list",
    "picture",
    "run_commands",
];

fn command_tool(spec: &CommandSpec, name: String, of_settings: &[(&str, &str)]) -> Tool {
    let hint = hints(spec.id);
    let mut description = format!(
        "{} Command `{}`. Lengths and coordinates are in millimetres, angles in radians, Z is up.",
        spec.help.en, spec.id
    );
    if spec.id == "edit.select" {
        description.push_str(
            " Choose by elements, storey or name, by filter with mode, or by rounds alone.",
        );
    } else if spec
        .params
        .iter()
        .any(|param| matches!(param.kind, ParamKind::Elements) && param.name != "add")
    {
        description.push_str(" Without `elements` the current selection is used.");
    }
    if hint.destructive {
        description.push_str(match spec.group {
            CommandGroup::File | CommandGroup::List => {
                " It may replace a document or overwrite a file."
            }
            _ => " It replaces or removes data; `edit__undo` takes the last step back.",
        });
    }
    let is_set = |param: &ParamSpec| of_settings.contains(&(spec.id, param.name));
    let mut schema = schema_of(spec.params, is_set);
    if spec.id == "sheathing.fasten"
        && let Some(elements) = schema
            .get_mut("properties")
            .and_then(|props| props.get_mut("elements"))
    {
        *elements = json!({"anyOf":[elements,{"type":"string","enum":["all"],"description":"Skip and name constructions without the requested sheet layer."}]});
    }
    if spec.id == "joint.edit" {
        schema.insert(
            "oneOf".into(),
            json!([{"required":["joint"]},{"required":["joints"]}]),
        );
    }
    Tool::new(name, description, Arc::new(schema))
        .with_title(spec.label.en)
        .annotate(annotations(&hint, spec.label.en))
}

pub fn annotations(hint: &Hints, title: &str) -> ToolAnnotations {
    ToolAnnotations::with_title(title)
        .read_only(hint.read_only)
        .destructive(hint.destructive)
        .idempotent(hint.idempotent)
        .open_world(false)
}

/// The JSON schema of a command's parameters.
pub fn input_schema(params: &[ParamSpec]) -> JsonObject {
    schema_of(params, |_| false)
}

fn schema_of(params: &[ParamSpec], is_set: impl Fn(&ParamSpec) -> bool) -> JsonObject {
    let mut properties = serde_json::Map::new();
    let mut required = Vec::new();
    for param in params {
        properties.insert(param.name.to_string(), param_schema(param, is_set(param)));
        let selection_fallback = matches!(param.kind, ParamKind::Elements);
        if matches!(param.fallback, Fallback::Required) && !selection_fallback {
            required.push(Value::String(param.name.to_string()));
        }
    }
    let mut schema = JsonObject::new();
    schema.insert("type".into(), json!("object"));
    schema.insert("properties".into(), Value::Object(properties));
    schema.insert("required".into(), Value::Array(required));
    schema.insert("additionalProperties".into(), json!(false));
    schema
}

fn param_schema(param: &ParamSpec, is_set: bool) -> Value {
    let label = param.label.en;
    let mut schema = serde_json::Map::new();
    let description: String = match param.kind {
        ParamKind::Length => {
            schema.insert("type".into(), json!("number"));
            format!("{label}. Millimetres.")
        }
        ParamKind::Angle => {
            schema.insert("type".into(), json!("number"));
            format!("{label}. Radians, not degrees (90 degrees is 1.5708).")
        }
        ParamKind::Count | ParamKind::CountFromZero => {
            schema.insert("type".into(), json!("integer"));
            let least = u8::from(param.kind == ParamKind::Count);
            if param.name == "bolts" {
                schema.insert("maximum".into(), json!(2));
            }
            schema.insert("minimum".into(), json!(least));
            format!("{label}. Whole number, at least {least}.")
        }
        ParamKind::Counts => {
            let one = json!({"type": "integer", "minimum": 1});
            let several = json!({"type": "array", "items": one, "minItems": 1});
            schema.insert("anyOf".into(), json!([one, several]));
            format!(
                "{label}. One whole number, or an array of them: the same is done to each, in one step."
            )
        }
        ParamKind::Number | ParamKind::Amount => {
            schema.insert("type".into(), json!("number"));
            format!("{label}. Number without a unit.")
        }
        ParamKind::Text if param.name == "collar_height" => {
            schema.insert(
                "anyOf".into(),
                json!([{"type":"number"},{"type":"string","maxLength":1000}]),
            );
            format!("{label}. Absolute millimetres or purlin.")
        }
        ParamKind::Text => {
            schema.insert("type".into(), json!("string"));
            if param.name == "filter" {
                schema.insert("maxLength".into(), json!(4000));
                format!(
                    "{label}. Separate attributes with semicolons and alternatives with commas. Use .. for inclusive ranges, e.g. length=3000..3500. Modes: replace, add, remove, narrow."
                )
            } else {
                schema.insert("maxLength".into(), json!(1000));
                format!("{label}. Text.")
            }
        }
        ParamKind::Flag => {
            schema.insert("type".into(), json!("boolean"));
            format!("{label}. true or false.")
        }
        ParamKind::Choice(choices) => {
            schema.insert("type".into(), json!("string"));
            schema.insert(
                "enum".into(),
                Value::Array(choices.iter().map(|choice| json!(choice.key)).collect()),
            );
            let list: Vec<String> = choices
                .iter()
                .map(|choice| format!("`{}` ({})", choice.key, choice.label.en))
                .collect();
            format!("{label}. One of: {}.", list.join(", "))
        }
        ParamKind::Point => {
            vector(&mut schema);
            if param.fallback == Fallback::Optional && param.name != "by" {
                schema.insert("minItems".into(), json!(2));
                format!(
                    "{label}. Point [x, y, z] in world coordinates, millimetres; with [x, y] a thing that is \
                     there keeps its height."
                )
            } else {
                format!("{label}. Point [x, y, z] in world coordinates, millimetres.")
            }
        }
        ParamKind::Direction => {
            vector(&mut schema);
            format!("{label}. Direction [x, y, z], any length above zero.")
        }
        ParamKind::Element => {
            schema.insert("type".into(), json!("integer"));
            schema.insert("minimum".into(), json!(0));
            format!("{label}. Element id, as listed by `list_elements`.")
        }
        ParamKind::Elements => {
            schema.insert("type".into(), json!("array"));
            schema.insert("items".into(), json!({ "type": "integer", "minimum": 0 }));
            schema.insert("maxItems".into(), json!(100_000));
            format!("{label}. Array of element ids. Left out: the current selection.")
        }
        ParamKind::Joint => {
            schema.insert("type".into(), json!("integer"));
            schema.insert("minimum".into(), json!(0));
            format!("{label}. Joint id, as listed by `list_joints`.")
        }
        ParamKind::Path => {
            schema.insert("type".into(), json!("string"));
            schema.insert("maxLength".into(), json!(1024));
            format!(
                "{label}. Absolute file path inside a folder that the user allowed for agents; \
                 other paths are refused."
            )
        }
        ParamKind::Points => {
            schema.insert("type".into(), json!("array"));
            schema.insert("items".into(), json!({ "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 }));
            format!("{label}. Array of points [x, y, z] in world coordinates, millimetres.")
        }
        ParamKind::PointLists => {
            schema.insert("type".into(), json!("array"));
            schema.insert("items".into(), json!({ "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 } }));
            format!("{label}. Array of lists of points [x, y, z], millimetres.")
        }
        ParamKind::Choices(choices) => {
            schema.insert("type".into(), json!("array"));
            schema.insert(
                "items".into(),
                json!({ "type": "string", "enum": choices.iter().map(|c| c.key).collect::<Vec<_>>() }),
            );
            let list: Vec<String> = choices
                .iter()
                .map(|choice| format!("`{}` ({})", choice.key, choice.label.en))
                .collect();
            format!("{label}. Any of: {}.", list.join(", "))
        }
        ParamKind::Keys => {
            schema.insert("type".into(), json!("array"));
            schema.insert(
                "items".into(),
                json!({ "type": "string", "minLength": 1, "maxLength": 200 }),
            );
            format!("{label}. Array of keys.")
        }
        ParamKind::Object => {
            schema.insert("type".into(), json!("object"));
            if param.name == "rounds" {
                format!(
                    r#"{label}. Use alone. Start empty with add, then add, narrow or remove. Each where maps attributes to arrays of alternatives. Use mm numbers or {{"min":3000,"max":3500}} for measures, booleans for flags and null for missing values."#
                )
            } else {
                format!("{label}. JSON object with parameters of another command.")
            }
        }
    };
    let mut description = description;
    match param.fallback {
        Fallback::Required => {
            if !matches!(param.kind, ParamKind::Elements) {
                description.push_str(" Required.");
            }
        }
        Fallback::Optional | Fallback::Number(_) if is_set => {
            description.push_str(" Optional. Without it the settings of the user count.");
        }
        Fallback::Optional => description.push_str(" Optional."),
        Fallback::Number(value) => {
            description.push_str(&format!(" Default {value}."));
            schema.insert("default".into(), json!(value));
        }
        Fallback::Text(text) => {
            description.push_str(&format!(" Default \"{text}\"."));
            schema.insert("default".into(), json!(text));
        }
        Fallback::Flag(flag) => {
            description.push_str(&format!(" Default {flag}."));
            schema.insert("default".into(), json!(flag));
        }
    }
    schema.insert("description".into(), Value::String(description));
    Value::Object(schema)
}

fn vector(schema: &mut serde_json::Map<String, Value>) {
    schema.insert("type".into(), json!("array"));
    schema.insert("items".into(), json!({ "type": "number" }));
    schema.insert("minItems".into(), json!(3));
    schema.insert("maxItems".into(), json!(3));
}

/// The text that tells an agent which tools exist and what they do, one line each.
pub fn command_overview(catalog: &Catalog) -> String {
    let mut lines = String::new();
    for (spec, tool) in catalog.specs().iter().zip(catalog.tools()) {
        let params: Vec<String> = spec
            .params
            .iter()
            .map(|param| match param.fallback {
                Fallback::Required if !matches!(param.kind, ParamKind::Elements) => {
                    param.name.to_string()
                }
                _ => format!("{}?", param.name),
            })
            .collect();
        lines.push_str(&format!(
            "- `{}` (tool `{}`): {} Parameters: {}.\n",
            spec.id,
            tool.name,
            spec.help.en,
            if params.is_empty() {
                "none".into()
            } else {
                params.join(", ")
            }
        ));
    }
    lines
}
