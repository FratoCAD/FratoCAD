//! What the tools return: structured content for programs, a short text for people and models.
//!
//! Text that comes from the model (names, groups, materials, comments, attributes, and the
//! messages of the host, which may quote them) is data. It only appears in fields meant for data,
//! with control characters removed and a length limit, and the short text never quotes it except
//! for the message of an error. What the program itself says has more room than a name, and where even
//! that ends, it ends behind a sentence and says how to read the rest.

use std::collections::BTreeMap;

use frato_command::{
    Cell, CommandError, DocumentState, ElementKind, ElementView, JointView, ListView, Message,
    ObjectRef, Outcome, PlaceView, plural,
};
use rmcp::model::{CallToolResult, ContentBlock};
use serde_json::{Map, Value, json};

use crate::bridge::BridgeError;

/// A name, a comment or another text from the model.
const MAX_TEXT: usize = 400;
/// A message of the program. The longest list twenty parts by name and explain what to do about them.
const MAX_MESSAGE: usize = 3000;
const MAX_NOTES: usize = 50;
/// All messages of one answer together.
const MAX_ANSWER: usize = 20_000;

/// The characters that the messages of one answer may still take.
#[derive(Debug)]
pub struct Room(usize);

impl Default for Room {
    fn default() -> Self {
        Self(MAX_ANSWER)
    }
}

impl Room {
    /// Takes the room for this message. False if there is not enough, and then none is left for a shorter one either:
    /// what is shown has no gaps.
    fn takes(&mut self, message: &str) -> bool {
        let left = self.0.checked_sub(message.chars().count());
        self.0 = left.unwrap_or(0);
        left.is_some()
    }
}

/// What a message is about, which decides how to read the part of it that is not shown.
#[derive(Debug, Clone, Copy)]
enum About {
    Command,
    Failure,
    Joint,
    List,
}

impl About {
    fn how_to_go_on(self) -> &'static str {
        match self {
            Self::Command => {
                "The command is done. `list_elements` and `list_joints` show what became of the elements; for fewer \
                 elements at a time a command says less at once."
            }
            Self::Failure => {
                "Nothing was changed. For fewer elements at a time the message is shorter."
            }
            Self::Joint => "`list_elements` shows the elements of the joint.",
            Self::List => "`list_elements` and `list_joints` show the elements themselves.",
        }
    }
}

fn without_controls(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().map(|c| if c.is_control() { ' ' } else { c })
}

/// A message of the program, control characters replaced by spaces. What it quotes is a text from the model and has no
/// more room than others. One that is too long ends behind a sentence, or behind a word if that would leave out most of
/// it, and says that there is more and how to read it.
fn said(text: &str, about: About) -> String {
    let text = with_short_quotes(text);
    let mut shown: String = without_controls(&text).take(MAX_MESSAGE).collect();
    let whole = text.chars().count();
    if whole <= MAX_MESSAGE {
        return shown;
    }
    let is_enough = |end: &usize| *end >= shown.len() / 2;
    // `No. 3` and `#4.` in the middle of a sentence are no end of it.
    let mut ends = shown.rmatch_indices(['.', '!', '?']).map(|(at, _)| at + 1);
    let sentence = ends.find(|end| {
        let mut rest = shown.get(*end..).unwrap_or_default().chars();
        rest.next() == Some(' ') && rest.next().is_some_and(char::is_uppercase)
    });
    let word = || shown.rfind(' ').filter(is_enough);
    let end = sentence.filter(is_enough).or_else(word);
    shown.truncate(end.unwrap_or(shown.len()));
    let missing = whole - shown.chars().count();
    let how = about.how_to_go_on();
    format!("{shown} […] [{missing} more characters are not shown. {how}]")
}

fn with_short_quotes(text: &str) -> String {
    let mut parts = text.split('“');
    let mut short = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (quoted, rest) = part.split_at(part.find('”').unwrap_or(part.len()));
        short.push('“');
        short.push_str(&clean(quoted));
        short.push_str(rest);
    }
    short
}

/// The messages of the program as far as there is room, and how many are left out.
fn notes<'a>(
    messages: impl Iterator<Item = &'a Message>,
    about: About,
    room: &mut Room,
) -> (Vec<String>, usize) {
    let mut messages = messages.peekable();
    let mut shown = Vec::new();
    while let Some(message) = messages.peek() {
        let message = said(&message.en, about);
        if shown.len() == MAX_NOTES || !room.takes(&message) {
            break;
        }
        shown.push(message);
        messages.next();
    }
    let count = shown.len();
    let more = messages.count();
    if more > 0 {
        let (are, how) = (plural(more, "note is", "notes are"), about.how_to_go_on());
        shown.push(format!("[{more} more {are} not shown. {how}]"));
    }
    (shown, count)
}

/// The command that a message offers, for whoever would have to read it out of the text otherwise.
fn way_on(message: &Message) -> Option<Map<String, Value>> {
    let next = message.next.as_ref()?;
    let mut way = Map::new();
    way.insert("command".into(), json!(next.id));
    way.insert("params".into(), Value::Object(next.params.clone()));
    Some(way)
}

/// Control characters replaced by spaces, length limited. For every text from the model.
pub fn clean(text: &str) -> String {
    let mut cleaned: String = without_controls(text).take(MAX_TEXT + 1).collect();
    if cleaned.chars().count() > MAX_TEXT {
        cleaned = cleaned.chars().take(MAX_TEXT).collect();
        cleaned.push('…');
    }
    cleaned
}

fn object_ref(object: &ObjectRef) -> Value {
    match object {
        ObjectRef::Element(id) => json!({ "kind": "element", "id": id }),
        ObjectRef::Joint(id) => json!({ "kind": "joint", "id": id }),
    }
}

pub fn refs(objects: &[ObjectRef]) -> Value {
    Value::Array(objects.iter().map(object_ref).collect())
}

/// `1232 elements and 81 joints`: nobody counts a timber and its cuts as one number.
pub fn counted(objects: &[ObjectRef]) -> String {
    let is_element = |object: &&ObjectRef| matches!(object, ObjectRef::Element(_));
    let elements = objects.iter().filter(is_element).count();
    let kinds = [
        (elements, plural(elements, "element", "elements")),
        (
            objects.len() - elements,
            plural(objects.len() - elements, "joint", "joints"),
        ),
    ];
    let kinds = kinds.iter().filter(|(count, _)| *count > 0);
    let kinds: Vec<String> = kinds.map(|(n, word)| format!("{n} {word}")).collect();
    kinds.join(" and ")
}

fn describe(objects: &[ObjectRef]) -> String {
    let elements: Vec<String> = objects
        .iter()
        .filter_map(|o| match o {
            ObjectRef::Element(id) => Some(format!("#{id}")),
            ObjectRef::Joint(_) => None,
        })
        .collect();
    let joints: Vec<String> = objects
        .iter()
        .filter_map(|o| match o {
            ObjectRef::Joint(id) => Some(format!("#{id}")),
            ObjectRef::Element(_) => None,
        })
        .collect();
    let mut parts = Vec::new();
    if !elements.is_empty() {
        parts.push(format!("element {}", ids(&elements)));
    }
    if !joints.is_empty() {
        parts.push(format!("joint {}", ids(&joints)));
    }
    parts.join(" and ")
}

fn ids(list: &[String]) -> String {
    if list.len() <= 12 {
        list.join(", ")
    } else {
        let head: Vec<&str> = list.iter().take(3).map(String::as_str).collect();
        let last = list.last().map_or("", String::as_str);
        format!("{} … {} ({} in all)", head.join(", "), last, list.len())
    }
}

/// The structured form of an outcome. `room` is what is left for its messages.
pub fn outcome_json(
    command: &str,
    outcome: &Outcome,
    revision: Option<u64>,
    room: &mut Room,
) -> Value {
    let messages = outcome.notes.iter().chain(&outcome.details);
    let (notes, shown) = notes(messages.clone(), About::Command, room);
    let ways = messages
        .take(shown)
        .enumerate()
        .filter_map(|(note, message)| {
            let mut way = way_on(message)?;
            way.insert("note".into(), json!(note));
            Some(Value::Object(way))
        });
    let next: Vec<Value> = ways.collect();
    let mut value = json!({
        "ok": true,
        "command": command,
        "created": refs(&outcome.created),
        "changed": refs(&outcome.changed),
        "removed": refs(&outcome.removed),
        "value": outcome.value,
        "notes": notes,
    });
    if let Some(object) = value.as_object_mut() {
        object.extend(revision.map(|revision| ("revision".into(), json!(revision))));
        if !next.is_empty() {
            object.insert("next".into(), Value::Array(next));
        }
    }
    value
}

/// One line for the model: what happened, by ids and counts only.
pub fn outcome_text(command: &str, outcome: &Outcome) -> String {
    let mut parts = Vec::new();
    if !outcome.created.is_empty() {
        parts.push(format!("created {}", describe(&outcome.created)));
    }
    if !outcome.changed.is_empty() {
        parts.push(format!("changed {}", describe(&outcome.changed)));
    }
    if !outcome.removed.is_empty() {
        parts.push(format!("removed {}", describe(&outcome.removed)));
    }
    if parts.is_empty() {
        parts.push("done".into());
    }
    let mut line = format!("{command}: {}.", parts.join("; "));
    if !outcome.value.is_null() {
        line.push_str(" The answer is in `value`.");
    }
    let notes = outcome.notes.len() + outcome.details.len();
    if notes > 0 {
        line.push_str(&format!(" {notes} note(s) in `notes`: read them."));
    }
    line
}

pub fn success(command: &str, outcome: &Outcome, revision: Option<u64>) -> CallToolResult {
    let mut result = CallToolResult::structured(outcome_json(
        command,
        outcome,
        revision,
        &mut Room::default(),
    ));
    result.content = vec![ContentBlock::text(outcome_text(command, outcome))];
    result
}

/// An error that a tool reports, with what to do about it.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolFailure {
    pub kind: &'static str,
    pub parameter: Option<String>,
    pub message: String,
    pub hint: String,
    /// The command that the message offers instead.
    next: Option<Map<String, Value>>,
}

impl ToolFailure {
    pub fn new(kind: &'static str, message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self {
            kind,
            parameter: None,
            message: said(&message.into(), About::Failure),
            hint: hint.into(),
            next: None,
        }
    }

    pub fn json(&self, command: &str) -> Value {
        let mut error = Map::new();
        error.insert("kind".into(), json!(self.kind));
        if let Some(parameter) = &self.parameter {
            error.insert("parameter".into(), json!(parameter));
        }
        error.insert("message".into(), json!(self.message));
        error.insert("hint".into(), json!(self.hint));
        if let Some(next) = &self.next {
            error.insert("next".into(), Value::Object(next.clone()));
        }
        json!({ "ok": false, "command": command, "error": error })
    }

    pub fn text(&self, command: &str) -> String {
        match &self.parameter {
            Some(parameter) => format!(
                "{command} failed ({}, parameter `{parameter}`): \"{}\" {}",
                self.kind, self.message, self.hint
            ),
            None => format!(
                "{command} failed ({}): \"{}\" {}",
                self.kind, self.message, self.hint
            ),
        }
    }

    pub fn result(&self, command: &str) -> CallToolResult {
        let mut result = CallToolResult::structured_error(self.json(command));
        result.content = vec![ContentBlock::text(self.text(command))];
        result
    }
}

fn message_en(message: &Message) -> &str {
    &message.en
}

/// The failure for an error of the host. `similar` lists commands in the same area, for a name
/// that is not known.
pub fn command_failure(error: &CommandError, similar: &[&str]) -> ToolFailure {
    let next = match error {
        CommandError::Unknown(_) => None,
        CommandError::BadParameter { message, .. }
        | CommandError::NotAvailable(message)
        | CommandError::Refused(message) => way_on(message),
    };
    let failure = failure_of(error, similar);
    ToolFailure { next, ..failure }
}

fn failure_of(error: &CommandError, similar: &[&str]) -> ToolFailure {
    match error {
        CommandError::Unknown(id) => {
            let mut hint =
                String::from("Nothing was changed. Use the name of one of the listed tools.");
            if !similar.is_empty() {
                hint.push_str(&format!(" Similar commands: {}.", similar.join(", ")));
            }
            ToolFailure::new("unknown_command", format!("unknown command {id}"), hint)
        }
        CommandError::BadParameter { name, message } => {
            let mut failure = ToolFailure::new(
                "bad_parameter",
                message_en(message),
                "Nothing was changed. Correct this parameter as its description in the tool schema says, \
                 and send the command again.",
            );
            failure.parameter = Some(clean(name));
            failure
        }
        CommandError::NotAvailable(message) => ToolFailure::new(
            "not_available",
            message_en(message),
            "Nothing was changed. The command cannot run in the current state. Read the message, \
             prepare what is missing (for example create or select elements; `document_state` and \
             `list_elements` show the state) and try again.",
        ),
        CommandError::Refused(message) => ToolFailure::new(
            "refused",
            message_en(message),
            "The command ran and was refused; the model is unchanged. Change the parameters or the \
             situation as the message says. Do not repeat the same call.",
        ),
    }
}

pub fn bridge_failure(error: &BridgeError) -> ToolFailure {
    match error {
        BridgeError::Closed => ToolFailure::new(
            "application_closing",
            "The application is closing or no longer answers.",
            "Nothing more can be done in this session. Stop and tell the user.",
        ),
        BridgeError::TimedOut { started: false } => ToolFailure::new(
            "timeout",
            "The application did not take the request in time.",
            "The command was not run and nothing changed. The application may be busy or in a dialog. \
             Wait a moment and try again, or ask the user.",
        ),
        BridgeError::TimedOut { started: true } => ToolFailure::new(
            "timeout",
            "The command was still running when the time limit ended.",
            "It may still finish. Call `document_state` and compare `revision` before repeating it, \
             so that it is not done twice.",
        ),
        BridgeError::Cancelled => ToolFailure::new(
            "cancelled",
            "The request was cancelled.",
            "The command did not run if it had not started. Check `document_state` before repeating.",
        ),
        BridgeError::Busy => ToolFailure::new(
            "busy",
            "Too many requests are waiting for the application.",
            "Wait a moment, then send fewer requests at once; prefer `run_commands` for a batch.",
        ),
    }
}

// ---- views --------------------------------------------------------------------------------

pub fn kind_name(kind: ElementKind) -> &'static str {
    match kind {
        ElementKind::Beam => "beam",
        ElementKind::RoundBeam => "round_beam",
        ElementKind::Panel => "panel",
        ElementKind::SteelBeam => "steel_beam",
        ElementKind::Body => "body",
    }
}

/// What `list_elements` can say about an element, besides its id.
pub const ELEMENT_FIELDS: [&str; 25] = [
    "kind",
    "profile",
    "name",
    "group",
    "subgroup",
    "storey",
    "material",
    "colour",
    "comment",
    "user",
    "length_mm",
    "width_mm",
    "height_mm",
    "start_mm",
    "end_mm",
    "axis",
    "up",
    "min_mm",
    "max_mm",
    "auxiliary",
    "bought",
    "visible",
    "selected",
    "part_number",
    "order_number",
];

/// The numbers with few places, which is all an agent needs and keeps the answer short.
fn rounded(numbers: [f64; 3], places: i32) -> [f64; 3] {
    let one = 10.0_f64.powi(places);
    // Adding zero makes a negative one positive.
    numbers.map(|number| (number * one).round() / one + 0.0)
}

/// The id and the named fields, all of them if none is named.
pub fn element_json(view: &ElementView, place: Option<&PlaceView>, fields: &[String]) -> Value {
    let mut all = all_of_element(view);
    if let (Some(place), Some(object)) = (place, all.as_object_mut()) {
        let millimetres = [
            ("start_mm", place.start),
            ("end_mm", place.end),
            ("min_mm", place.low),
            ("max_mm", place.high),
        ];
        for (key, point) in millimetres {
            object.insert(key.into(), json!(rounded(point, 2)));
        }
        for (key, direction) in [("axis", place.axis), ("up", place.up)] {
            object.insert(key.into(), json!(rounded(direction, 6)));
        }
    }
    if let (false, Some(object)) = (fields.is_empty(), all.as_object_mut()) {
        object.retain(|key, _| key == "id" || fields.contains(key));
    }
    all
}

fn all_of_element(view: &ElementView) -> Value {
    let user: BTreeMap<String, String> = view
        .user
        .iter()
        .take(50)
        .map(|(key, value)| (clean(key), clean(value)))
        .collect();
    json!({
        "id": view.id,
        "kind": kind_name(view.kind),
        "name": clean(&view.name),
        "group": clean(&view.group),
        "subgroup": clean(&view.subgroup),
        "storey": clean(&view.storey),
        "material": clean(&view.material),
        "colour": view.colour,
        "comment": clean(&view.comment),
        "user": user,
        "profile": view.profile,
        "length_mm": view.length,
        "width_mm": view.width,
        "height_mm": view.height,
        "auxiliary": view.auxiliary,
        "bought": view.bought,
        "visible": view.visible,
        "selected": view.selected,
        "part_number": view.part_number,
        "order_number": view.order_number,
    })
}

fn joint_json(view: &JointView) -> Value {
    json!({
        "id": view.id,
        "label": view.label.en,
        "elements": view.elements,
        "enabled": view.enabled,
        "issue": view.issue.as_ref().map(|issue| said(&issue.en, About::Joint)),
        "edit_command": view.edit_command,
        "params": view.params,
        "references": view.references.iter().map(|(name, word)| json!({"param": name, "to": word.en})).collect::<Vec<_>>(),
    })
}

pub fn document_json(
    state: &DocumentState,
    element_count: usize,
    joint_count: usize,
    selected: Vec<u64>,
) -> Value {
    json!({
        "path": state.path.as_ref().map(|path| clean(&path.to_string_lossy())),
        "modified": state.modified,
        "undo": state.undo.as_ref().map(|m| clean(&m.en)),
        "redo": state.redo.as_ref().map(|m| clean(&m.en)),
        "revision": state.revision,
        "element_count": element_count,
        "joint_count": joint_count,
        "selected": selected,
    })
}

fn cell_json(cell: &Cell) -> Value {
    match cell {
        Cell::Empty => Value::Null,
        Cell::Text(text) => json!(clean(text)),
        Cell::Integer(number) => json!(number),
        Cell::Number { value, .. } => json!(value),
    }
}

/// The first of these joints, up to `limit`, as many as there is room for with what is wrong about them. A page may
/// end early, and the next one goes on behind it.
pub fn joints_json<'a>(joints: impl Iterator<Item = &'a JointView>, limit: usize) -> Vec<Value> {
    let mut room = Room::default();
    let fits = |joint: &Value| {
        room.takes(
            joint
                .get("issue")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        )
    };
    joints
        .take(limit)
        .map(joint_json)
        .take_while(fits)
        .collect()
}

/// The part list as columns and rows, `rows` limited to a page. Sums between the rows are left out:
/// whoever adds up a column must not count twice.
pub fn list_json(table: &ListView, offset: usize, limit: usize) -> Value {
    let columns: Vec<Value> = table
        .columns
        .iter()
        .map(|column| json!({ "key": column.key, "label": column.label.en, "unit": column.unit }))
        .collect();
    let parts = || table.rows.iter().filter(|row| !row.is_subtotal);
    let total = parts().count();
    let rows: Vec<Value> = parts()
        .skip(offset)
        .take(limit)
        .map(|row| Value::Array(row.cells.iter().map(cell_json).collect()))
        .collect();
    let end = offset.saturating_add(rows.len());
    json!({
        "columns": columns,
        "rows": rows,
        "totals": table.totals.iter().map(cell_json).collect::<Vec<_>>(),
        "notes": notes(table.notes.iter(), About::List, &mut Room::default()).0,
        "total_rows": total,
        "offset": offset,
        "next_offset": (end < total).then_some(end),
    })
}

/// Reads the optional `offset` and `limit` of a listing.
pub fn page_of(arguments: &Map<String, Value>) -> Result<(usize, usize), String> {
    let number = |key: &str, default: u64, max: u64| -> Result<u64, String> {
        match arguments.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(value) => match value.as_u64() {
                Some(number) if number <= max => Ok(number),
                _ => Err(format!("`{key}` must be a whole number from 0 to {max}")),
            },
        }
    };
    let offset = number("offset", 0, u64::from(u32::MAX))?;
    let limit = number("limit", 50, 500)?;
    if limit == 0 {
        return Err("`limit` must be at least 1".into());
    }
    Ok((offset as usize, limit as usize))
}

#[cfg(test)]
mod tests {
    use frato_command::Next;

    use super::*;

    #[test]
    fn model_text_loses_control_characters_and_length() {
        assert_eq!(clean("a\nb\u{1b}[31mc"), "a b [31mc");
        let long = "x".repeat(2000);
        assert!(clean(&long).chars().count() <= MAX_TEXT + 1);
    }

    /// 300 sentences of 26 characters with their spaces are 8099 characters. 3000 hold 111 of them with 110 spaces, 2996:
    /// 5103 are missing. `timber ` 1000 times is 7000, and 3000 hold 428 whole words with 427 spaces, 2995.
    #[test]
    fn a_message_is_whole_or_ends_behind_a_sentence() {
        let cuts = |count| vec!["Timber #3 is cut by No. 4."; count].join(" ");
        let words = "timber ".repeat(1000);
        let kept = vec!["timber"; 428].join(" ");
        for (text, shown, missing) in [
            // Longer than a name may be.
            (cuts(20), cuts(20), None),
            (cuts(300), cuts(111), Some(5103)),
            (words.clone(), kept.clone(), Some(4005)),
            // The one short sentence at the start is not all there is to say.
            (
                format!("Cut. T{words}"),
                format!("Cut. T{}", vec!["timber"; 427].join(" ")),
                Some(4012),
            ),
            // A text from the drawing has its 400 characters.
            (
                format!("The plan “{}” is there.", "x".repeat(2000)),
                format!("The plan “{}…” is there.", "x".repeat(400)),
                None,
            ),
        ] {
            let more =
                missing.map(|missing| format!(" […] [{missing} more characters are not shown. "));
            let said = said(&text, About::Command);
            let rest = said.strip_prefix(&shown).unwrap_or(&said);
            match more {
                Some(more) => assert!(rest.starts_with(&more), "{rest}"),
                None => assert_eq!(rest, ""),
            }
        }
    }

    /// 50 notes, or 20000 characters for all commands of an answer together: 7 messages of 2996 characters are 20972.
    #[test]
    fn an_answer_has_an_end_and_counts_the_rest() {
        let long = "Timber #3 is cut by No. 4. ".repeat(111);
        for (text, count, shown) in [("Cut.", 53, 50), (long.trim_end(), 9, 6)] {
            let outcome = Outcome {
                notes: vec![Message::new(text, "Geschnitten."); count],
                ..Outcome::default()
            };
            let mut room = Room::default();
            let answer = outcome_json("beam.create", &outcome, None, &mut room);
            let notes = answer["notes"].as_array().unwrap();
            assert_eq!(notes.len(), shown + 1);
            let last = notes[shown].as_str().unwrap();
            assert!(last.starts_with("[3 more notes are not shown. "), "{last}");
            // The next command of the same answer has what is left.
            let next = outcome_json("beam.create", &outcome, None, &mut room);
            let is_full = text.len() > 4;
            assert_eq!(next["notes"].as_array().unwrap().len() == 1, is_full);
        }
        // A page of joints ends there, and the next one begins behind it.
        let joint = JointView {
            id: 1,
            label: frato_command::Text::new("Tenon", "Zapfen"),
            elements: vec![1, 2],
            enabled: true,
            issue: Some(Message::new(long.trim_end(), "Geschnitten.")),
            edit_command: "joint.tenon",
            params: Value::Null,
            references: Vec::new(),
            by_rule: None,
        };
        assert_eq!(joints_json(vec![joint; 9].iter(), 500).len(), 6);
    }

    #[test]
    fn the_summary_names_ids_not_text_and_a_way_on_comes_as_data() {
        let way = Next {
            id: "house.settle",
            label: frato_command::Text::new("Bring along", "Nachziehen"),
            params: Map::from_iter([("wall".to_owned(), json!(3))]),
        };
        let outcome = Outcome {
            created: vec![ObjectRef::Element(3), ObjectRef::Joint(1)],
            notes: vec![Message::new("Bolts are missing.", "Bolzen fehlen.")],
            details: vec![Message::new("Axes: 7.", "Achsen: 7.").going_on(way.clone())],
            ..Outcome::default()
        };
        assert_eq!(
            outcome_text("beam.create", &outcome),
            "beam.create: created element #3 and joint #1. 2 note(s) in `notes`: read them."
        );
        let answer = outcome_json("beam.create", &outcome, None, &mut Room::default());
        assert_eq!(answer["notes"], json!(["Bolts are missing.", "Axes: 7."]));
        let next = json!({ "command": "house.settle", "params": { "wall": 3 } });
        let mut of_note = next.clone();
        of_note["note"] = json!(1);
        assert_eq!(answer["next"], json!([of_note]));
        let refused = CommandError::Refused(Message::new("No.", "Nein.").going_on(way));
        let failure = command_failure(&refused, &[]).json("beam.create");
        assert_eq!(failure["error"]["next"], next);
    }
}
