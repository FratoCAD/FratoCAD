//! What was actually written. Rows belong to the session, not to an undo step.
//! Only `Row` goes into a drawing; local evidence is a different type and channel.
mod local;

use crate::permit::Shared;
use crate::plan_sheets::PrintedPlan;
use crate::plan_sheets::drawing_list::State as PrintState;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use frato_command::{CommandError, Message, Outcome};
use frato_io_native::paths::{file_key, start_file};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Session;
use crate::doc::{Doc, FileDoc};
use crate::params::{Args, bad};
pub use local::ExportStore;
use local::{Evidence, Local, Permit};

const MAX_ROWS: usize = 200;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    number: u64,
    command: String,
    values: Value,
    file: String,
    written: u64,
    stale: bool,
    // A diagnostic for this run, not a command parameter or a drawing field.
    #[serde(skip)]
    missing_plans: Vec<String>,
    // For parts=selected, not a second selection on the screen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    selected: Vec<u64>,
}

impl Row {
    fn valid(&self) -> bool {
        self.number != 0
            && !self.command.is_empty()
            && self.command.len() <= 128
            && !self.file.is_empty()
            && self.file.len() <= 1024
            && self
                .values
                .as_object()
                .is_some_and(|map| !map.contains_key("path"))
            // The empty selection adds five bytes (`[`, `,[]` and `]`). Count
            // any frozen selection against the same budget as the parameters.
            && serde_json::to_vec(&(&self.values, &self.selected))
                .is_ok_and(|v| v.len() <= 64 * 1024 + 5)
    }
}

/// A snapshot for display. Nothing here authorises a write.
pub struct ExportRow {
    pub number: u64,
    pub command: String,
    pub values: Value,
    pub file: String,
    pub written: u64,
    pub stale: bool,
    pub missing_plans: Vec<String>,
    pub selected: Vec<u64>,
    pub permitted: bool,
}

#[derive(Clone)]
struct Entry {
    row: Row,
    state: Option<u64>,
    visible: Option<u64>,
    prints: Option<Arc<Prints>>,
    permit: Option<Permit>,
}

// The list of plans also reports the print marks. Other exports depend on the
// model alone. Both identities follow undo and redo with the snapshot.
#[derive(Clone, Copy)]
struct State {
    model: u64,
    printed: u64,
    visible: u64,
}

impl State {
    fn for_row(self, row: &Row) -> u64 {
        if row.command == "list.export"
            && row.values.get("layout").and_then(Value::as_str) == Some("drawings")
        {
            self.printed
        } else {
            self.model
        }
    }
}

/// Only these inputs, not the latest print of a similarly named plan.
pub(crate) enum Mark {
    /// With the key that the drawing keeps it by.
    Plan(String, PrintedPlan),
    Drawing(u64, String, Option<[u8; 32]>),
    Part(u64, String),
}

pub(crate) fn mark(print: Mark) {
    FILES.with_borrow_mut(|current| {
        if let Some(capture) = current {
            capture.marks.push(print);
        }
    });
}

type Checked = ((u64, u64), bool);

struct Prints {
    marks: Vec<Mark>,
    scope: u64,
    checked: Mutex<Option<Checked>>,
}

impl Row {
    fn visibility(&self, state: State) -> Option<u64> {
        (self.values.get("parts").and_then(Value::as_str) == Some("visible")
            || self.command == "sheet.view"
            || self.command == "sheet.plan"
                && self
                    .values
                    .get("elements")
                    .and_then(Value::as_array)
                    .is_none_or(Vec::is_empty))
        .then_some(state.visible)
    }

    // The old pages alone cannot detect an additional page in a live set.
    fn scope(&self, doc: &Doc) -> u64 {
        let mut hash = DefaultHasher::new();
        match self.command.as_str() {
            "drawing.print" if self.values.get("all").and_then(Value::as_bool) == Some(true) => {
                for drawing in doc.drawings.iter() {
                    drawing.id.hash(&mut hash);
                }
            }
            "drawing.print" => {
                let set = self
                    .values
                    .get("set")
                    .and_then(Value::as_str)
                    .and_then(|v| v.parse::<u64>().ok());
                if let Some(set) = doc.drawings.sets().iter().find(|s| Some(s.id) == set) {
                    set.plans.hash(&mut hash);
                }
            }
            "load.sheets" if self.values.get("load").is_none() => {
                doc.loads.loads.len().hash(&mut hash)
            }
            "sheet.part" | "sheet.plans" | "sheet.ground_plan" | "sheet.permit" => {
                for (id, part) in doc.model.elements() {
                    id.hash(&mut hash);
                    part.attributes.group.hash(&mut hash);
                    part.attributes.storey.hash(&mut hash);
                    (part.role == frato_timber::Role::Auxiliary).hash(&mut hash);
                    part.is_bought.hash(&mut hash);
                }
                for assembly in doc.assemblies.iter() {
                    assembly.id.hash(&mut hash);
                    assembly.members.hash(&mut hash);
                    assembly.children.hash(&mut hash);
                }
            }
            _ => {}
        }
        hash.finish()
    }
}

impl Entry {
    fn current(&self, session: &Session, state: State, shared: &Shared) -> bool {
        let Some(old) = self.state else { return false };
        let visible = self.row.visibility(state);
        if old == state.for_row(&self.row) && self.visible == visible {
            return true;
        }
        let Some(prints) = &self.prints else {
            return false;
        };
        let key = (state.model, visible.unwrap_or_default());
        let Ok(mut cache) = prints.checked.lock() else {
            return false;
        };
        if let Some((at, current)) = *cache
            && at == key
        {
            return current;
        }
        let doc = session.history.state();
        let same = prints.scope == self.row.scope(doc)
            && prints.marks.iter().all(|mark| match mark {
                Mark::Plan(key, plan) => {
                    serde_json::from_value(plan.request.clone())
                        .ok()
                        .and_then(|mut request| {
                            session.print_matches(key, plan, &mut request, shared).ok()
                        })
                        == Some(PrintState::Current)
                }
                Mark::Drawing(id, saved, layout) => {
                    session.drawing_matches(*id, saved, *layout, shared)
                }
                Mark::Part(id, saved) => session.part_input(*id, shared).is_ok_and(|now| {
                    doc.print_state(saved, &now.fingerprint()) == PrintState::Current
                }),
            });
        *cache = Some((key, same));
        same
    }

    fn at(&self, session: &Session, state: State, shared: &Shared) -> Row {
        Row {
            stale: !self.current(session, state, shared),
            ..self.row.clone()
        }
    }
}

#[derive(Default)]
pub(crate) struct Exports {
    entries: Vec<Entry>,
    next: u64,
    // These numbers may be sparse or include u64::MAX. Removing an imported row
    // must not make its number available to an unrelated export.
    imported: BTreeSet<u64>,
    // Print-only snapshots have a different saved marker but the same export content.
    // Drop aliases when neither history nor a reader holds that snapshot any more.
    prints: BTreeMap<u64, (Weak<Doc>, State)>,
    local: Local,
}

impl Session {
    fn export_state(&self) -> State {
        let id = self.history.state_id();
        let mut state = self.exports.prints.get(&id).map_or(
            State {
                model: id,
                printed: id,
                visible: 0,
            },
            |(_, state)| *state,
        );
        let mut hash = DefaultHasher::new();
        self.visibility.hidden().hash(&mut hash);
        self.visibility.guests().hash(&mut hash);
        state.visible = hash.finish();
        state
    }

    pub fn exports(&self) -> Vec<ExportRow> {
        let state = self.export_state();
        let shared = Shared::new(false);
        self.exports
            .entries
            .iter()
            .map(|entry| {
                let row = entry.at(self, state, &shared);
                ExportRow {
                    number: row.number,
                    command: row.command,
                    values: row.values,
                    file: row.file,
                    written: row.written,
                    stale: row.stale,
                    missing_plans: row.missing_plans,
                    selected: row.selected,
                    permitted: entry.permit.is_some(),
                }
            })
            .collect()
    }

    /// Remove just this row. An error means the change is in memory only.
    pub fn forget_export(&mut self, number: u64) -> Result<bool, Message> {
        let entries = &mut self.exports.entries;
        let Some(index) = entries.iter().position(|entry| entry.row.number == number) else {
            return Ok(false);
        };
        entries.remove(index);
        self.store_change(number, None)?;
        Ok(true)
    }

    pub(crate) fn read_exports(&mut self, raw: Option<Value>, notes: &mut Vec<Message>) {
        let Some(raw) = raw else { return };
        let values = match raw {
            Value::Array(values) => values,
            _ => vec![Value::Null],
        };
        let mut dropped = 0;
        for (index, value) in values.into_iter().enumerate() {
            if index < MAX_ROWS
                && let Ok(row) = serde_json::from_value::<Row>(value)
                && row.valid()
                && self.exports.imported.insert(row.number)
            {
                self.exports.entries.push(Entry {
                    row,
                    state: None,
                    visible: None,
                    prints: None,
                    permit: None,
                });
            } else {
                dropped += 1;
            }
        }
        if dropped != 0 {
            notes.push(Message::new(
                format!("Skipped {dropped} invalid or excess export rows."),
                format!("{dropped} ungültige oder überzählige Ausgabezeilen ausgelassen."),
            ));
        }
    }

    pub(crate) fn export_rows(&self, document: &mut FileDoc) {
        self.write_rows(&self.exports.entries, document);
    }

    /// Only file-producing commands collect evidence. Even a failed command may already
    /// have placed some of its files. Never infer them from names or a success message.
    pub(crate) fn capture_export(
        &mut self,
        id: &str,
        params: &Value,
        args: &Args,
        run: impl FnOnce(&mut Self) -> Result<Outcome, CommandError>,
    ) -> Result<Outcome, CommandError> {
        let endings = endings(id);
        if endings.is_none() && id != "sheet.renew" {
            return if args.text("path").is_some() && id != "file.save" {
                collecting(self.path.clone(), || run(self)).0
            } else {
                run(self)
            };
        }
        if let (Some(endings), Some(path)) = (endings, args.text("path"))
            && id.starts_with("list.")
        {
            check_ending(Path::new(path.trim()), endings)?;
        }
        let mut before = self.export_state();
        let previous = self.history.state_id();
        let prior = self.history.snapshot();
        let (mut result, capture) = collecting(self.path.clone(), || run(self));
        if self.history.state_id() != previous {
            let now = self.history.state();
            if prior.printed != now.printed
                || prior.printed_plans != now.printed_plans
                || prior.drawings != now.drawings
            {
                before.printed = self.history.state_id();
            }
            self.exports
                .prints
                .retain(|_, (doc, _)| doc.strong_count() != 0);
            self.exports.prints.insert(
                self.history.state_id(),
                (std::sync::Arc::downgrade(&self.history.snapshot()), before),
            );
        }
        if let Some(endings) = endings
            && !capture.files.is_empty()
            && let Err(note) =
                self.remember(id, params, args, endings, capture, result.as_ref().ok())
            && let Ok(outcome) = &mut result
        {
            outcome.notes.push(note);
        }
        result
    }

    fn remember(
        &mut self,
        id: &str,
        params: &Value,
        args: &Args,
        endings: &[&str],
        capture: Capture,
        outcome: Option<&Outcome>,
    ) -> Result<(), Message> {
        let invalid = || {
            Message::new(
                "Written but not remembered: check the file ending, name and size of the parameters.",
                "Geschrieben, aber nicht gemerkt: Dateiendung, Namen und Umfang der Angaben prüfen.",
            )
        };
        let path = Path::new(args.text("path").ok_or_else(invalid)?);
        if !path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| endings.iter().any(|e| s.eq_ignore_ascii_case(e)))
        {
            return Err(invalid());
        }
        let target = real_name(path).ok_or_else(invalid)?;
        let folder = self.exports.local.folder();
        let file = stored_name(folder, &target).ok_or_else(invalid)?;
        let mut values = params.as_object().cloned().ok_or_else(invalid)?;
        values.remove("path");
        if id == "sheet.part" {
            values.remove("only_stale");
        }
        if let Some(ids) = args.elements("elements").filter(|ids| !ids.is_empty()) {
            values.insert(
                "elements".into(),
                json!(ids.iter().map(|id| id.0).collect::<Vec<_>>()),
            );
        }
        let mut selected = Vec::new();
        if args.choice("parts") == Some("selected") {
            selected = self.selection();
        }
        if id == "drawing.print" && args.flag("all") != Some(true) {
            let plans = &self.history.state().drawings;
            if let Some(name) = args.text("set").map(str::trim).filter(|s| !s.is_empty()) {
                // As in set_called: a number takes precedence over a name.
                let sets = plans.sets();
                let set = sets
                    .iter()
                    .find(|s| Some(s.id) == name.parse().ok())
                    .or_else(|| {
                        sets.iter()
                            .find(|s| s.name.to_lowercase() == name.to_lowercase())
                    })
                    .ok_or_else(invalid)?;
                values.insert("set".into(), json!(set.id.to_string()));
            } else if args.count("drawing").is_none()
                && args.keys("drawings").is_none_or(<[_]>::is_empty)
            {
                let plan = plans.iter().next().ok_or_else(invalid)?;
                values.insert("drawing".into(), json!(plan.id));
            }
        }
        let key = file_key(&target);
        let old =
            self.exports.entries.iter().find(|entry| {
                file_key(&folder.unwrap_or(Path::new("")).join(&entry.row.file)) == key
            });
        let number = if let Some(entry) = old {
            entry.row.number
        } else {
            if self.exports.entries.len() >= MAX_ROWS {
                return Err(Message::new(
                    "Written but not remembered. Take one of the 200 rows off first.",
                    "Geschrieben, aber nicht gemerkt. Erst eine der 200 Zeilen herausnehmen.",
                ));
            }
            self.exports.fresh()
        };
        let missing_plans: Vec<_> = outcome
            .and_then(|out| out.value.get("missing_plans"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        let complete = outcome.is_some() && missing_plans.is_empty();
        let row = Row {
            missing_plans,
            number,
            command: id.into(),
            values: Value::Object(values),
            file,
            selected,
            written: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            stale: !complete,
        };
        if !row.valid() {
            return Err(invalid());
        }
        let permit = if self.exports.local.read_only {
            None
        } else {
            Permit::written(target, capture.files)
        };
        if let Some(new) = &permit {
            new.displace(
                self.exports
                    .entries
                    .iter_mut()
                    .filter_map(|entry| entry.permit.as_mut()),
            );
        }
        let state = self.export_state();
        let entry = Entry {
            state: complete.then(|| state.for_row(&row)),
            visible: row.visibility(state),
            prints: (complete && !capture.marks.is_empty()).then(|| {
                Arc::new(Prints {
                    scope: row.scope(self.history.state()),
                    marks: capture.marks,
                    checked: Mutex::new(None),
                })
            }),
            row,
            permit,
        };
        if let Some(old) = self
            .exports
            .entries
            .iter_mut()
            .find(|old| old.row.number == number)
        {
            *old = entry.clone();
        } else {
            self.exports.entries.push(entry.clone());
        }
        self.store_change(number, Some(entry))
    }
}

impl Exports {
    pub(crate) fn reset(&mut self) {
        self.entries.clear();
        self.prints.clear();
        self.next = 0;
        self.imported.clear();
        self.local.reset();
    }

    fn fresh(&mut self) -> u64 {
        loop {
            self.next = self.next.wrapping_add(1);
            if self.next != 0 && !self.imported.contains(&self.next) {
                return self.next;
            }
        }
    }
}

impl Session {
    fn write_rows(&self, entries: &[Entry], doc: &mut FileDoc) {
        let state = self.export_state();
        if !entries.is_empty() {
            let shared = Shared::new(false);
            let rows = entries
                .iter()
                .map(|entry| entry.at(self, state, &shared))
                .collect::<Vec<_>>();
            doc.rest.insert("exports".into(), json!(rows));
        }
    }
}

/// A successful write can still leave plans out. Append names, never infer
/// completeness from translated notes or from the number of files written.
pub(crate) fn missing_plans(outcome: &mut Outcome, names: impl IntoIterator<Item = String>) {
    let mut names = names.into_iter().peekable();
    if names.peek().is_some()
        && let Some(answer) = outcome.value.as_object_mut()
        && let Some(missing) = answer
            .entry("missing_plans")
            .or_insert_with(|| json!([]))
            .as_array_mut()
    {
        missing.extend(names.map(Value::String));
    }
}

/// Refuses a name that says of itself to be something else than what is written.
fn check_ending(path: &Path, endings: &[&str]) -> Result<(), CommandError> {
    let own = path.extension();
    if own.is_some_and(|own| {
        endings
            .iter()
            .any(|ending| own.eq_ignore_ascii_case(ending))
    }) {
        return Ok(());
    }
    let all: Vec<String> = endings.iter().map(|ending| format!(".{ending}")).collect();
    let all = all.join(", ");
    Err(bad(
        "path",
        format!("must end in one of these: {all}"),
        format!("muss auf eine dieser Endungen enden: {all}"),
    ))
}

fn endings(id: &str) -> Option<&'static [&'static str]> {
    Some(match id {
        "list.export"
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
        | "list.energy" => &["xlsx", "csv", "pdf"],
        "sheet.part" | "sheet.plan" | "sheet.plans" | "sheet.view" | "sheet.ground_plan"
        | "sheet.permit" | "load.sheets" | "drawing.print" => &["pdf", "svg", "dxf"],
        "file.export_step" => &["step", "stp"],
        "file.export_ifc" => &["ifc"],
        "file.export_mesh" => &["glb", "stl"],
        "file.export_btlx" => &["btlx"],
        _ => return None,
    })
}

// A split export need not create the requested file. Resolve only its parent.
fn real_name(path: &Path) -> Option<PathBuf> {
    let path = std::path::absolute(path).ok()?;
    Some(start_file(path.parent()?).ok()?.join(path.file_name()?))
}

fn stored_name(folder: Option<&Path>, target: &Path) -> Option<String> {
    if let Some(folder) = folder
        && let Ok(relative) = target.strip_prefix(folder)
    {
        return Some(relative.to_str()?.replace('\\', "/"));
    }
    Some(target.to_str()?.to_owned())
}

#[derive(Default)]
struct Capture {
    marks: Vec<Mark>,
    drawing: Option<PathBuf>,
    files: Vec<Option<Evidence>>,
}

thread_local! {
    static FILES: RefCell<Option<Capture>> = const { RefCell::new(None) };
}

fn collecting<T>(drawing: Option<PathBuf>, run: impl FnOnce() -> T) -> (T, Capture) {
    struct Restore(Option<Capture>);
    impl Drop for Restore {
        fn drop(&mut self) {
            FILES.set(self.0.take());
        }
    }
    let _restore = Restore(FILES.replace(Some(Capture {
        drawing,
        ..Default::default()
    })));
    let result = run();
    (result, FILES.take().unwrap_or_default())
}

// Check actual names, including every sibling of a split output, before placement.
pub(crate) fn check_output(path: &Path) -> Result<(), CommandError> {
    let key = |path: &Path| {
        start_file(path)
            .ok()
            .or_else(|| real_name(path))
            .map(|p| file_key(&p))
    };
    FILES.with_borrow(|current| {
        if let Some(drawing) = current.as_ref().and_then(|capture| capture.drawing.as_deref())
            && let Some(open) = key(drawing)
            && key(path).as_ref() == Some(&open)
        {
            return Err(CommandError::Refused(Message::new(
                "An output cannot replace the open drawing. Choose another file.",
                "Eine Ausgabe darf die geöffnete Zeichnung nicht ersetzen. Bitte eine andere Datei wählen.",
            )));
        }
        Ok(())
    })
}

pub(crate) fn placed(path: &Path, bytes: &[u8]) {
    FILES.with_borrow_mut(|current| {
        if let Some(capture) = current {
            capture.files.push(Evidence::of(path, bytes));
        }
    });
}

#[test]
fn every_file_command_has_an_export_policy() {
    use frato_command::{ParamKind, PathAccess};
    for spec in crate::modules::SPECS.iter() {
        for param in spec.params.iter().filter(|p| p.kind == ParamKind::Path) {
            let covered = match spec.path_access(param) {
                Some(PathAccess::Read | PathAccess::Folder) => true,
                Some(PathAccess::Write) => {
                    endings(spec.id).is_some()
                        || matches!(
                            spec.id,
                            "file.save"
                                | "settings.keys_save"
                                | "sheet.renew"
                                | "file.export_details"
                                | "file.export_titles"
                                | "file.export_materials"
                                | "file.export_names"
                                | "file.export_layouts"
                                | "file.export_presets"
                        )
                }
                None => false,
            };
            assert!(covered, "No export policy for {}.{}", spec.id, param.name);
        }
    }
}
