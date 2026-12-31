//! The four flat places beside parts. Only the shelf is refreshed automatically;
//! neither a refresh nor an inspection imports anything into a profile or drawing.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};

use frato_command::{CommandError, Message, Outcome};
use frato_io_native::{Output, read_file, reason};
use frato_materials::{MAX_ROWS, Material, Materials};
use serde_json::{Map, Value, json};

use crate::catalog::{Catalog, checked_name};
use crate::commands::refused;
use crate::detail_files::{group_bytes, is_group_file, one_group};
use crate::detail_groups::{DetailGroups, Group, MAX_GROUPS, same_name};
use crate::doc::{FileDoc, Opened};
use crate::params::{Args, bad, need};
use crate::session::Session;

type Result<T> = std::result::Result<T, CommandError>;
const MIB: u64 = 1 << 20;
const PLACES: [Place; 4] = [
    Place::Materials,
    Place::Details,
    Place::Presets,
    Place::Template,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Materials,
    Details,
    Presets,
    Template,
}

impl Place {
    fn info(self) -> (&'static str, &'static str, &'static str, u64) {
        match self {
            Self::Materials => ("materials", "Materialien", "csv", MIB),
            Self::Details => ("details", "Details", "fratodetails", 8 * MIB),
            Self::Presets => ("presets", "Vorgaben", "json", MIB),
            Self::Template => ("template", "Zeichnungsvorlagen", "frato", 1024 * MIB),
        }
    }

    fn file(self, name: &str) -> String {
        let start = if self == Self::Template { "." } else { "" };
        format!("{start}{name}.{}", self.info().2)
    }

    fn stem(self, path: &Path) -> Option<String> {
        if !path
            .extension()?
            .to_str()?
            .eq_ignore_ascii_case(self.info().2)
        {
            return None;
        }
        let stem = path.file_stem()?.to_str()?;
        let name = if self == Self::Template {
            stem.strip_prefix('.')?
        } else {
            stem
        };
        valid_name(name, "name").ok()?;
        Some(name.to_owned())
    }
}

pub(crate) fn reserved(group: &str) -> bool {
    PLACES.iter().any(|place| same_name(place.info().1, group))
}

pub(crate) fn short(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    stem.len() <= 8
        && stem
            .rsplit_once('~')
            .is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
}

fn valid_name(name: &str, param: &str) -> Result<()> {
    if name.trim() != name || short(name) || checked_name(name, param).is_err() {
        let (en, de) = match param {
            "catalog" => ("Template", "Vorlage"),
            "group" => ("Group", "Gruppe"),
            _ => ("Name", "Name"),
        };
        return Err(bad(
            param,
            format!("{en}: Use one file name of 1 to 80 characters, without a path."),
            format!("{de}: Einen Dateinamen mit 1 bis 80 Zeichen ohne Pfad angeben."),
        ));
    }
    Ok(())
}

/// Keep the parameter key for scripts but give the missing field its label.
pub(crate) fn input_error(
    spec: &frato_command::CommandSpec,
    params: &Value,
    error: CommandError,
) -> CommandError {
    if (spec.id.starts_with("catalog.put_") || spec.id.starts_with("catalog.get_"))
        && let CommandError::BadParameter { name, .. } = &error
        && let Some(field) = spec.params.iter().find(|p| p.name == name.as_str())
        && matches!(field.fallback, frato_command::Fallback::Required)
        && params.get(name.as_str()).is_none()
    {
        return bad(
            name,
            format!("{}: Required.", field.label.en),
            format!("{}: Bitte angeben.", field.label.de),
        );
    }
    error
}

fn unavailable(path: &Path) -> CommandError {
    let path = path.display();
    refused(
        format!("{path} is unavailable."),
        format!("{path} ist nicht erreichbar."),
    )
}

fn stale(path: &Path) -> CommandError {
    let path = path.display();
    refused(
        format!("{path} changed. Read the file again."),
        format!("{path} hat sich geändert. Lies die Datei erneut."),
    )
}

fn occupied(name: &str) -> CommandError {
    refused(
        format!("{name} already exists. Nothing was replaced."),
        format!("{name} ist schon vorhanden. Nichts wurde ersetzt."),
    )
}

fn empty(name: &str) -> CommandError {
    refused(
        format!("There is nothing to transfer for {name}."),
        format!("Für {name} gibt es nichts zu übernehmen."),
    )
}

fn no_profile() -> CommandError {
    refused(
        "A profile cannot be saved here.",
        "Hier lässt sich kein Profil speichern.",
    )
}

pub(crate) fn problem(error: CommandError) -> Message {
    match error {
        CommandError::BadParameter { message, .. }
        | CommandError::Refused(message)
        | CommandError::NotAvailable(message) => message,
        CommandError::Unknown(id) => Message::new(
            format!("Unknown command: {id}"),
            format!("Unbekannter Befehl: {id}"),
        ),
    }
}

fn broken(path: &Path, why: Message) -> CommandError {
    let path = path.display();
    refused(
        format!("Cannot read {path}: {}", why.en),
        format!("{path} lässt sich nicht lesen: {}", why.de),
    )
}

pub(crate) fn limit(path: &Path, n: u64) -> Message {
    let path = path.display();
    Message::new(
        format!("{path}: limit reached ({n})."),
        format!("{path}: Grenze erreicht ({n})."),
    )
}

fn read_only(path: &Path) -> CommandError {
    let path = path.display();
    refused(
        format!("{path} is read-only."),
        format!("{path} ist schreibgeschützt."),
    )
}

fn failed(path: &Path, why: Message) -> CommandError {
    let path = path.display();
    refused(
        format!("Could not write {path}: {}", why.en),
        format!("{path} wurde nicht geschrieben: {}", why.de),
    )
}

fn invalid() -> Message {
    Message::new("Invalid file.", "Ungültige Datei.")
}

/// True for everything that stands for another place, on Windows also junctions and mounted directories. A folder that
/// a cloud service keeps in step is a reparse point too, but no link.
pub(crate) fn linked(meta: &fs::Metadata) -> bool {
    meta.is_symlink()
}

/// Work from the top down so that even a metadata query never traverses a link.
pub(crate) fn safe_path(path: &Path) -> bool {
    let mut here = PathBuf::new();
    for component in path.components() {
        use std::path::Component;
        match component {
            Component::ParentDir => return false,
            Component::Normal(name) => {
                if name
                    .to_str()
                    .is_none_or(|s| short(s) || s.contains(':') || s.ends_with(['.', ' ']))
                {
                    return false;
                }
                here.push(name);
                match fs::symlink_metadata(&here) {
                    Ok(meta) if linked(&meta) => return false,
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return false,
                    _ => {}
                }
            }
            _ => here.push(component),
        }
    }
    true
}

/// The parent has already been checked. Keep literal part names such as PART~1
/// entered by hand, but not a short alias for a different file.
pub(crate) fn plain_part(file: &Path) -> bool {
    match fs::symlink_metadata(file) {
        Ok(meta) if !linked(&meta) && meta.is_file() => {
            !file.file_stem().and_then(|s| s.to_str()).is_some_and(short)
                || fs::canonicalize(file).is_ok_and(|real| real.file_name() == file.file_name())
        }
        Err(e) => e.kind() == io::ErrorKind::NotFound,
        _ => false,
    }
}

fn check(path: &Path) -> Result<()> {
    if safe_path(path) {
        Ok(())
    } else {
        Err(unavailable(path))
    }
}

fn read(path: &Path, max: u64) -> Result<Option<Vec<u8>>> {
    check(path)?;
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Ok(meta) if meta.is_file() && !linked(&meta) => {
            if meta.len() > max {
                return Err(CommandError::Refused(limit(path, max)));
            }
            read_file(path, max)
                .map(Some)
                .map_err(|e| broken(path, reason(&e)))
        }
        _ => Err(unavailable(path)),
    }
}

fn make(folder: &Path) -> Result<()> {
    check(folder)?;
    if !folder.exists() {
        fs::create_dir_all(folder).map_err(|e| {
            if e.kind() == io::ErrorKind::PermissionDenied {
                read_only(folder)
            } else {
                failed(folder, reason(&e))
            }
        })?;
    }
    check(folder)?;
    if !folder.is_dir() {
        return Err(unavailable(folder));
    }
    Ok(())
}

/// All three writers (catalogue, settings and profile detail) compare exact bytes
/// again after sync. Creation additionally uses a no-clobber placement.
fn commit(
    path: &Path,
    old: Option<&[u8]>,
    bytes: &[u8],
    max: u64,
    still_here: impl FnOnce(&Path) -> bool,
) -> Result<()> {
    if bytes.len() as u64 > max {
        return Err(CommandError::Refused(limit(path, max)));
    }
    check(path)?;
    if fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.permissions().readonly()) {
        return Err(read_only(path));
    }
    let output = Output::plan([path])
        .map_err(|e| failed(path, e.message().clone()))?
        .pop()
        .ok_or_else(|| unavailable(path))?;
    if output.exists() != old.is_some() {
        return Err(stale(path));
    }
    let mut changed = false;
    let result = output.write_checked(bytes, |sibling| {
        changed = !still_here(sibling) || !read(path, max).is_ok_and(|now| now.as_deref() == old);
        !changed
    });
    result.map_err(|e| {
        if changed {
            stale(path)
        } else {
            failed(path, e.message().clone())
        }
    })
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Shelf {
    pub materials: Vec<Material>,
    pub groups: DetailGroups,
    pub entries: Vec<(&'static str, String)>,
    pub notes: Vec<Message>,
    // Only the automatic shelf view uses stamps. A Put always compares bytes.
    stamps: BTreeMap<PathBuf, Option<(std::time::SystemTime, u64)>>,
}

#[derive(Debug, Default)]
pub(crate) struct Revisions([RandomState; 2]);

impl Revisions {
    // Opaque within this session. A refresh changes neither the keys nor the
    // user's last inspection. The full resolved file name includes kind and stem.
    fn of(&self, path: &Path, bytes: &[u8]) -> Result<String> {
        let real = fs::canonicalize(path).map_err(|_| unavailable(path))?;
        let [a, b] = self
            .0
            .each_ref()
            .map(|state| state.hash_one((&real, path, bytes)));
        Ok(format!("{a:016x}{b:016x}"))
    }
}

fn directory(path: &Path, max: usize) -> Result<(Vec<PathBuf>, bool)> {
    check(path)?;
    let mut entries = match fs::read_dir(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((Vec::new(), false)),
        Err(e) => return Err(broken(path, reason(&e))),
        Ok(entries) => entries,
    };
    let files = entries
        .by_ref()
        .take(max)
        .map(|e| {
            e.map(|entry| entry.path())
                .map_err(|e| broken(path, reason(&e)))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((files, entries.next().is_some()))
}

fn unique(paths: &[PathBuf], wanted: &Path) -> Result<PathBuf> {
    let name = wanted
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| unavailable(wanted))?;
    let mut found = paths.iter().filter(|p| {
        p.file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.to_lowercase() == name.to_lowercase())
    });
    let path = found.next().map_or(wanted, PathBuf::as_path);
    if found.next().is_some() {
        return Err(occupied(name));
    }
    check(path)?;
    Ok(path.to_owned())
}

impl Catalog {
    fn target(&self, place: Place, name: &str, sibling: Option<&Path>) -> Result<PathBuf> {
        let root = self.root()?;
        if self.chosen && !root.is_dir() {
            return Err(unavailable(root));
        }
        let (paths, cut) = directory(root, super::catalog::MAX_ENTRIES)?;
        if cut {
            return Err(CommandError::Refused(limit(
                root,
                super::catalog::MAX_ENTRIES as u64,
            )));
        }
        let folder = unique(&paths, &root.join(place.info().1))?;
        let (mut files, cut) = directory(&folder, 5000 + usize::from(sibling.is_some()))?;
        if let Some(temp) = sibling {
            files.retain(|file| file.file_name() != temp.file_name());
        }
        if cut || files.len() > 5000 {
            return Err(CommandError::Refused(limit(&folder, 5000)));
        }
        unique(&files, &folder.join(place.file(name)))
    }
}

fn rows(bytes: &[u8]) -> Result<Vec<Material>> {
    let text = std::str::from_utf8(bytes).map_err(|_| CommandError::Refused(invalid()))?;
    let parsed = frato_materials::from_csv(text).map_err(|e| {
        refused(
            format!("Line {}: {}", e.line, e.en),
            format!("Zeile {}: {}", e.line, e.de),
        )
    })?;
    if let Some((line, unit)) = parsed.left_out.first() {
        return Err(refused(
            format!("Line {line}: unknown unit {unit}."),
            format!("Zeile {line}: unbekannte Einheit {unit}."),
        ));
    }
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for (line, row) in parsed.rows.into_iter().rev() {
        let row = row.checked().ok_or_else(|| {
            refused(
                format!("Line {line}: invalid material."),
                format!("Zeile {line}: ungültiges Material."),
            )
        })?;
        if seen.insert(row.name.to_lowercase()) && !row.is_as_shipped() {
            rows.push(row);
        }
    }
    if rows.len() > MAX_ROWS {
        return Err(too_many_rows());
    }
    rows.reverse();
    Ok(Materials::new(&[], &rows).profile().to_vec())
}

fn too_many_rows() -> CommandError {
    refused("At most 1,000 materials.", "Höchstens 1.000 Materialien.")
}

fn duplicate(first: &Path, next: &Path) -> Message {
    let (a, b) = (first.display(), next.display());
    Message::new(
        format!("Duplicate in {a} and {b}. Using {a}."),
        format!("Doppelt in {a} und {b}. Es gilt {a}."),
    )
}

fn stamp(path: &Path) -> Option<(std::time::SystemTime, u64)> {
    let meta = fs::symlink_metadata(path).ok()?;
    if linked(&meta) {
        return None;
    }
    Some((meta.modified().ok()?, meta.len()))
}

impl Shelf {
    fn unchanged(&self, root: &Path) -> bool {
        // The root has been checked. BTreeMap visits every stamped directory
        // before its files; a replaced directory or link ends the check there.
        self.stamps.contains_key(root)
            && self
                .stamps
                .iter()
                .all(|(path, known)| known.is_some() && stamp(path) == *known)
    }

    fn scan(root: &Path) -> Result<Self> {
        let mut shelf = Self::default();
        shelf.stamps.insert(root.to_owned(), stamp(root));
        let mut left = 32 * MIB;
        let mut sources = BTreeMap::<String, PathBuf>::new();
        let mut groups = Vec::<PathBuf>::new();
        let (paths, cut) = directory(root, super::catalog::MAX_ENTRIES)?;
        if cut {
            shelf
                .notes
                .push(limit(root, super::catalog::MAX_ENTRIES as u64));
        }
        for place in PLACES {
            let (kind, dir, _, max) = place.info();
            let found = unique(&paths, &root.join(dir)).and_then(|folder| {
                if folder.exists() {
                    shelf.stamps.insert(folder.clone(), stamp(&folder));
                }
                directory(&folder, 5000).map(|files| (folder, files))
            });
            let (folder, (files, cut)) = match found {
                Ok(found) => found,
                Err(e) => {
                    shelf.stamps.insert(root.join(dir), None);
                    shelf.notes.push(problem(e));
                    continue;
                }
            };
            if cut {
                shelf.notes.push(limit(&folder, 5000));
            }
            let mut files: Vec<_> = files
                .into_iter()
                .filter_map(|path| Some((place.stem(&path)?, path)))
                .collect();
            files.sort_by_cached_key(|(_, path)| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                (name.to_lowercase(), name.into_owned())
            });
            let mut ambiguous = BTreeSet::new();
            for pair in files.windows(2) {
                if let [(a, _), (b, _)] = pair
                    && same_name(a, b)
                {
                    ambiguous.insert(a.to_lowercase());
                }
            }
            for (name, path) in files {
                // What another program holds for a moment is read at the next look, although its time stays the same.
                let seen = stamp(&path);
                shelf.stamps.insert(path.clone(), None);
                let mut accept = || -> Result<()> {
                    if ambiguous.contains(&name.to_lowercase()) {
                        return Err(occupied(&name));
                    }
                    check(&path)?;
                    let meta = fs::symlink_metadata(&path).map_err(|_| unavailable(&path))?;
                    if !meta.is_file() || linked(&meta) {
                        return Err(unavailable(&path));
                    }
                    if matches!(place, Place::Presets | Place::Template) {
                        shelf.stamps.insert(path.clone(), seen);
                        return Ok(());
                    }
                    if meta.len() > max {
                        return Err(CommandError::Refused(limit(&path, max)));
                    }
                    if meta.len() > left {
                        return Err(CommandError::Refused(limit(&path, 32 * MIB)));
                    }
                    left -= meta.len();
                    let bytes = read(&path, meta.len())?.ok_or_else(|| unavailable(&path))?;
                    shelf.stamps.insert(path.clone(), seen);
                    if place == Place::Materials {
                        let mut incoming = rows(&bytes).map_err(|e| broken(&path, problem(e)))?;
                        let mut reported = BTreeSet::new();
                        incoming.retain(|row| {
                            if let Some(old) = sources.get(&row.name.to_lowercase()) {
                                if reported.insert(old) {
                                    shelf.notes.push(duplicate(old, &path));
                                }
                                false
                            } else {
                                true
                            }
                        });
                        if shelf.materials.len() + incoming.len() > MAX_ROWS {
                            return Err(CommandError::Refused(limit(&path, MAX_ROWS as u64)));
                        }
                        for row in incoming {
                            sources.insert(row.name.to_lowercase(), path.clone());
                            shelf.materials.push(row);
                        }
                    } else {
                        let group = one_group(&bytes).map_err(|e| broken(&path, e))?;
                        let known = shelf.groups.groups.iter().zip(&groups).find(|(old, _)| {
                            old.id == group.id || same_name(&old.name, &group.name)
                        });
                        if let Some((_, first)) = known {
                            shelf.notes.push(duplicate(first, &path));
                        } else if groups.len() >= MAX_GROUPS {
                            return Err(CommandError::Refused(limit(&path, MAX_GROUPS as u64)));
                        } else {
                            groups.push(path.clone());
                            shelf.groups.groups.push(group);
                        }
                    }
                    Ok(())
                };
                match accept() {
                    Ok(()) => shelf.entries.push((kind, name)),
                    Err(e) => shelf.notes.push(problem(e)),
                }
            }
        }
        Ok(shelf)
    }
}

/// Parse the container before accepting an inspection or replacement as well as a Get.
fn drawing(bytes: &[u8]) -> Result<(Opened, Vec<Message>)> {
    let loaded = crate::doc::newest_format()
        .from_bytes::<FileDoc>(bytes)
        .map_err(|e| CommandError::Refused(e.message().clone()))?;
    Ok(Opened::of(loaded.package))
}

fn depth(value: &Value, remaining: usize) -> bool {
    match value {
        Value::Array(values) => remaining > 0 && values.iter().all(|v| depth(v, remaining - 1)),
        Value::Object(map) => remaining > 0 && map.values().all(|v| depth(v, remaining - 1)),
        _ => true,
    }
}

impl Session {
    /// Install after loading the profile rows. Pending edits are not a disk baseline.
    pub fn set_material_file(&mut self, file: Option<PathBuf>) {
        self.catalog.settings = file;
        self.catalog.baseline = self.profile_materials().to_vec();
        self.catalog.committed = None;
    }

    /// Advance only after the window has saved its settings successfully.
    pub fn materials_saved(&mut self, rows: &[Material]) {
        self.catalog.baseline = rows.to_vec();
    }

    /// The window can advance its saved baseline without a second profile write.
    pub fn take_committed_materials(&mut self) -> Option<Vec<Material>> {
        self.catalog.committed.take()
    }

    /// After a change of its own: that can fall into the same tick of the clock as the look before it, and then no
    /// time tells of it.
    pub(crate) fn reread_shelf(&mut self) {
        self.catalog.shelf.stamps.clear();
        self.refresh_shelf();
    }

    pub(crate) fn refresh_shelf(&mut self) -> bool {
        let shelf = match self.catalog.root() {
            Ok(root) if self.catalog.shelf.unchanged(root) => return false,
            Ok(root) if root.is_dir() => Shelf::scan(root).unwrap_or_else(|e| Shelf {
                notes: vec![problem(e)],
                ..Shelf::default()
            }),
            _ => Shelf::default(),
        };
        if shelf == self.catalog.shelf {
            return false;
        }
        let changed = shelf.materials != self.catalog.shelf.materials;
        self.catalog.shelf = shelf;
        if changed {
            self.set_profile_materials(self.profile_materials().to_vec());
        }
        true
    }

    // The comparison concerns data that travels. Folder prices are separate.
    pub(crate) fn material_differences(&self) -> Vec<Message> {
        if self.catalog.shelf.materials.is_empty() {
            return Vec::new();
        }
        let here = self.materials.drawing().iter().chain(self.carried.values());
        let by_name: BTreeMap<_, _> = self
            .catalog
            .shelf
            .materials
            .iter()
            .map(|row| (row.name.to_lowercase(), row))
            .collect();
        let mut seen = BTreeSet::new();
        let mut notes = Vec::new();
        for row in here {
            let name = &row.name;
            let key = name.to_lowercase();
            let Some(other) = by_name.get(&key) else {
                continue;
            };
            if !seen.insert(key) || row.says_the_same(other) {
                continue;
            }
            let values =
                |row: &Material| crate::materials::row_value(row, frato_materials::Layer::Drawing);
            let (own, shared) = (values(row), values(other));
            let Some(fields) = own.as_object() else {
                continue;
            };
            let mut differences = fields.iter().filter_map(|(key, value)| {
                let new = shared.get(key)?;
                if value == new || matches!(key.as_str(), "price" | "unit") {
                    return None;
                }
                Some(if key == "density" {
                    (
                        format!("{} kg/m³", row.density),
                        format!("{} kg/m³", other.density),
                    )
                } else {
                    (format!("{key}: {value}"), format!("{key}: {new}"))
                })
            });
            if let Some((a, b)) = differences.next() {
                notes.push(Message::new(
                    format!("{name}: drawing {a}, catalogue {b}. The drawing keeps its values."),
                    format!("{name}: Zeichnung {a}, Katalog {b}. Die Werte der Zeichnung bleiben erhalten."),
                ));
            }
        }
        notes
    }

    fn validate_entry(&mut self, place: Place, bytes: &[u8]) -> Result<()> {
        if bytes.len() as u64 > place.info().3 {
            return Err(CommandError::Refused(invalid()));
        }
        match place {
            Place::Materials => rows(bytes).map(drop),
            Place::Details => one_group(bytes).map(drop).map_err(CommandError::Refused),
            Place::Template => drawing(bytes).map(drop),
            Place::Presets => {
                let value: Value =
                    serde_json::from_slice(bytes).map_err(|_| CommandError::Refused(invalid()))?;
                if !depth(&value, 64) {
                    return Err(refused(
                        "Nesting exceeds 64 levels.",
                        "Mehr als 64 Ebenen ineinander.",
                    ));
                }
                self.catalog_presets(bytes, false).map(drop)
            }
        }
    }

    pub(crate) fn inspect_catalog(&mut self, args: &Args) -> Result<Option<Value>> {
        let place = match (args.choice("kind"), args.text("name")) {
            (None, None) => return Ok(None),
            (Some(kind), _) => PLACES
                .into_iter()
                .find(|p| p.info().0 == kind)
                .ok_or_else(|| bad("kind", "Kind: Required.", "Art: Bitte angeben."))?,
            _ => return Err(bad("kind", "Kind: Required.", "Art: Bitte angeben.")),
        };
        let name = args
            .text("name")
            .ok_or_else(|| bad("name", "Name: Required.", "Name: Bitte angeben."))?;
        valid_name(name, "name")?;
        let path = self.catalog.target(place, name, None)?;
        let Some(bytes) = read(&path, place.info().3)? else {
            return Ok(Some(Value::Null));
        };
        self.validate_entry(place, &bytes)
            .map_err(|e| broken(&path, problem(e)))?;
        Ok(Some(Value::String(self.catalog.keys.of(&path, &bytes)?)))
    }

    fn put_bytes(
        &mut self,
        place: Place,
        name: &str,
        args: &Args,
        prices: bool,
    ) -> Result<(Vec<u8>, usize)> {
        match place {
            Place::Materials => {
                let mut own: Vec<_> = self
                    .materials
                    .profile()
                    .iter()
                    .filter(|row| !row.is_as_shipped())
                    .cloned()
                    .collect();
                if !prices {
                    for row in &mut own {
                        row.price = None;
                    }
                }
                own.retain(|row| !row.is_as_shipped());
                if own.is_empty() {
                    return Err(empty(name));
                }
                Ok((frato_materials::to_csv(&own, true).into_bytes(), own.len()))
            }
            Place::Details => {
                let group = need(args.text("group"), "group")?;
                self.profile.read();
                let file = self
                    .profile
                    .catalog_source(group)
                    .ok_or_else(|| empty(group))?;
                let bytes = read(file, 8 * MIB)?.ok_or_else(|| empty(group))?;
                let row = one_group(&bytes).map_err(|why| broken(file, why))?;
                if self.profile.by_name(group) != Some(&row) {
                    return Err(stale(file));
                }
                Ok((group_bytes(row).map_err(CommandError::Refused)?, 1))
            }
            Place::Presets => {
                if self
                    .history
                    .state()
                    .presets
                    .values()
                    .all(BTreeMap::is_empty)
                {
                    return Err(empty(name));
                }
                self.preset_bytes()
            }
            Place::Template => {
                let (format, package) = self.package(true).map_err(CommandError::Refused)?;
                let bytes = format
                    .to_bytes(&package)
                    .map_err(|e| CommandError::Refused(e.message().clone()))?;
                Ok((bytes, 1))
            }
        }
    }

    fn put_entry(&mut self, place: Place, name: &str, args: &Args, prices: bool) -> Result<usize> {
        let path = self.catalog.target(place, name, None)?;
        let max = place.info().3;
        let old = read(&path, max)?;
        match (args.text("revision"), old.as_deref()) {
            (None, None) => {}
            (None, Some(_)) => return Err(occupied(name)),
            (Some(token), Some(bytes)) if token == self.catalog.keys.of(&path, bytes)? => {
                self.validate_entry(place, bytes)
                    .map_err(|e| broken(&path, problem(e)))?;
            }
            _ => return Err(stale(&path)),
        }
        let (bytes, count) = self.put_bytes(place, name, args, prices)?;
        if bytes.len() as u64 > max {
            return Err(CommandError::Refused(limit(&path, max)));
        }
        self.validate_entry(place, &bytes)
            .map_err(|e| failed(&path, problem(e)))?;
        let root = self.catalog.root()?;
        if self.catalog.chosen && !root.is_dir() {
            return Err(unavailable(root));
        }
        make(root)?;
        let real = fs::canonicalize(root).map_err(|_| unavailable(root))?;
        let folder = path.parent().ok_or_else(|| unavailable(&path))?;
        check(folder)?;
        if !folder.exists() {
            fs::create_dir(folder).map_err(|e| failed(folder, reason(&e)))?;
        }
        commit(&path, old.as_deref(), &bytes, max, |sibling| {
            // Creating needs a free slot; only a replacement uses no extra one.
            self.catalog
                .target(place, name, old.as_ref().map(|_| sibling))
                .is_ok_and(|now| now == path)
                && fs::canonicalize(root).is_ok_and(|now| now == real)
        })?;
        Ok(count)
    }

    fn get_materials(&mut self, incoming: Vec<Material>, prices: bool) -> Result<usize> {
        let add = |rows: &mut Vec<_>| Self::import_rows(rows, incoming.clone(), prices);
        self.edit_materials(true, add)?;
        Ok(incoming.len())
    }

    /// Keep writes the named row even if it is unchanged in the drawing.
    pub(crate) fn edit_materials(
        &mut self,
        importing: bool,
        edit: impl Fn(&mut Vec<Material>) -> Result<()>,
    ) -> Result<()> {
        let mut kept = self.profile_materials().to_vec();
        edit(&mut kept)?;
        if !importing && self.catalog.settings.is_none() {
            self.set_profile_materials(kept);
            return Ok(());
        }
        let file = self
            .catalog
            .settings
            .as_ref()
            .filter(|_| self.profile.is_allowed())
            .ok_or_else(no_profile)?;
        let old = read(file, MIB)?;
        let mut settings: Map<String, Value> = match old.as_deref() {
            Some(bytes) => {
                serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes))
                    .map_err(|_| broken(file, invalid()))?
            }
            None => Map::new(),
        };
        // Compare both ways, including order (alias precedence) and a deleted last row.
        let mut disk: Vec<Material> = settings
            .get("materials")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| broken(file, invalid()))?
            .unwrap_or_default();
        for row in &mut disk {
            *row = row.checked().ok_or_else(|| stale(file))?;
        }
        if importing && disk != self.catalog.baseline {
            return Err(stale(file));
        }
        edit(&mut disk)?;
        if importing && disk == self.catalog.baseline && kept == self.profile_materials() {
            return Ok(());
        }
        settings.insert(
            "materials".into(),
            serde_json::to_value(&disk).map_err(|_| failed(file, invalid()))?,
        );
        let bytes = serde_json::to_vec_pretty(&settings).map_err(|_| failed(file, invalid()))?;
        make(file.parent().ok_or_else(no_profile)?)?;
        commit(file, old.as_deref(), &bytes, MIB, |_| true)?;
        self.materials_saved(&disk);
        self.catalog.committed = Some(kept.clone());
        self.set_profile_materials(kept);
        Ok(())
    }

    fn import_rows(kept: &mut Vec<Material>, incoming: Vec<Material>, prices: bool) -> Result<()> {
        for mut row in incoming {
            if !prices {
                row.price = None;
            }
            if let Some(local) = kept.iter().find(|local| same_name(&row.name, &local.name)) {
                if !prices {
                    row.price = local.price;
                }
                if !row.says_the_same(local) {
                    return Err(occupied(&row.name));
                }
            } else {
                kept.push(row);
            }
        }
        if kept.len() > MAX_ROWS {
            return Err(too_many_rows());
        }
        Ok(())
    }

    fn get_group(&mut self, group: Group) -> Result<()> {
        let folder = self
            .profile
            .destination()
            .ok_or_else(no_profile)?
            .to_owned();
        check(&folder)?;
        self.profile.read();
        let mut identical = false;
        for known in self.profile.groups() {
            if known.id == group.id || same_name(&known.name, &group.name) {
                if known != &group {
                    return Err(occupied(&group.name));
                }
                identical = true;
            }
        }
        if identical {
            return Ok(());
        }
        let (files, cut) = directory(&folder, 5000)?;
        if cut {
            return Err(CommandError::Refused(limit(&folder, 5000)));
        }
        if self.profile.groups().len() >= MAX_GROUPS
            || files.iter().filter(|file| is_group_file(file)).count() >= MAX_GROUPS
        {
            return Err(CommandError::Refused(limit(&folder, MAX_GROUPS as u64)));
        }
        valid_name(&group.name, "group")?;
        let file = unique(&files, &folder.join(Place::Details.file(&group.name)))?;
        if file.exists() {
            return Err(occupied(&group.name));
        }
        let bytes = group_bytes(group).map_err(CommandError::Refused)?;
        one_group(&bytes).map_err(CommandError::Refused)?;
        make(&folder)?;
        commit(&file, None, &bytes, 8 * MIB, |_| true)?;
        self.profile.read();
        Ok(())
    }

    fn fetch(&self, place: Place, name: &str) -> Result<(PathBuf, Vec<u8>)> {
        let path = self.catalog.target(place, name, None)?;
        let bytes = read(&path, place.info().3)?.ok_or_else(|| empty(name))?;
        Ok((path, bytes))
    }

    pub(crate) fn new_from_catalog(&mut self, name: &str) -> Result<Outcome> {
        valid_name(name, "catalog")?;
        let (path, bytes) = self.fetch(Place::Template, name)?;
        let (mut opened, notes) = drawing(&bytes).map_err(|e| broken(&path, problem(e)))?;
        opened.doc.project.begin_anew();
        opened.doc.energy = Default::default();
        self.start_with(opened, true, None);
        self.refresh_catalog();
        Ok(Outcome {
            notes,
            value: json!({"kind":"template","name":name,"count":1}),
            ..Outcome::default()
        })
    }

    pub(crate) fn catalog_transfer(&mut self, id: &str, args: &Args) -> Result<Outcome> {
        let place = PLACES
            .into_iter()
            .find(|p| {
                id.rsplit_once('_')
                    .is_some_and(|(_, key)| p.info().0 == key)
            })
            .ok_or_else(|| CommandError::Unknown(id.to_owned()))?;
        let name = need(args.text("name"), "name")?;
        valid_name(name, "name")?;
        let prices = args.flag("prices") == Some(true);
        let mut outcome = Outcome::default();
        let count = if id.starts_with("catalog.put_") {
            self.put_entry(place, name, args, prices)?
        } else {
            let (path, bytes) = self.fetch(place, name)?;
            match place {
                Place::Materials => {
                    let incoming = rows(&bytes).map_err(|e| broken(&path, problem(e)))?;
                    if incoming.is_empty() {
                        return Err(empty(name));
                    }
                    self.get_materials(incoming, prices)?
                }
                Place::Details => {
                    self.get_group(one_group(&bytes).map_err(|e| broken(&path, e))?)?;
                    1
                }
                Place::Presets => {
                    self.validate_entry(place, &bytes)
                        .map_err(|e| broken(&path, problem(e)))?;
                    let (result, count) = self.catalog_presets(&bytes, true)?;
                    outcome = result;
                    count
                }
                Place::Template => return Err(CommandError::Unknown(id.to_owned())),
            }
        };
        outcome.value = json!({"kind":place.info().0,"name":name,"count":count});
        if place == Place::Materials {
            if let Some(map) = outcome.value.as_object_mut() {
                map.insert("prices".into(), prices.into());
            }
            if !prices {
                outcome.notes.push(Message::new(
                    "Prices were left out.",
                    "Preise wurden weggelassen.",
                ));
            }
        }
        self.refresh_catalog();
        outcome
            .notes
            .extend(self.catalog.shelf.notes.iter().cloned());
        Ok(outcome)
    }
}
