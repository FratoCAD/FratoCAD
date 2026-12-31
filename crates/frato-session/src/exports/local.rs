//! Recognition and local evidence. No drawing field is read as a permit.
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use frato_command::Message;
use frato_io_native::paths::{drawing_target, start_file};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{Entry, MAX_ROWS, Row, Shared, file_key, real_name, stored_name};
use crate::Session;
use crate::doc::FileDoc;

/// The host owns the profile. Replace only if another window has not changed this
/// drawing's entry since we read it. Never write on behalf of an agent.
pub trait ExportStore: Send + Sync {
    fn get(&self, drawing: &Path) -> Option<Value>;
    fn replace(&self, drawing: &Path, previous: Option<&Value>, value: Value) -> bool;
}

type Hash = [u8; 32];

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Stamp {
    length: u64,
    modified: Duration,
    hash: Hash,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Evidence {
    target: PathBuf,
    stamp: Option<Stamp>,
}

impl Evidence {
    pub(super) fn of(path: &Path, bytes: &[u8]) -> Option<Self> {
        let target = start_file(path).ok()?;
        let meta = fs::metadata(&target).ok()?;
        let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        if !meta.is_file() || meta.len() != bytes.len() as u64 {
            return None;
        }
        Some(Self {
            target,
            stamp: Some(Stamp {
                length: meta.len(),
                modified,
                hash: Sha256::digest(bytes).into(),
            }),
        })
    }

    fn moved(&self, target: PathBuf) -> Option<Self> {
        let meta = match fs::symlink_metadata(&target) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Some(Self {
                    target,
                    stamp: None,
                });
            }
            Ok(meta) if meta.is_file() => meta,
            _ => return None,
        };
        let stamp = self.stamp.as_ref()?;
        let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        if meta.len() != stamp.length || modified != stamp.modified {
            return None;
        }
        let mut file = File::open(&target)
            .ok()?
            .take(stamp.length.saturating_add(1));
        let mut hash = Sha256::new();
        let mut buffer = [0; 16384];
        loop {
            let count = file.read(&mut buffer).ok()?;
            if count == 0 {
                break;
            }
            hash.update(buffer.get(..count)?);
        }
        let bytes: Hash = hash.finalize().into();
        (bytes == stamp.hash).then(|| Self {
            target,
            stamp: self.stamp.clone(),
        })
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Permit {
    requested: PathBuf,
    files: Vec<Evidence>,
}

impl Permit {
    pub(super) fn written(requested: PathBuf, files: Vec<Option<Evidence>>) -> Option<Self> {
        Some(Self {
            requested,
            files: files.into_iter().collect::<Option<_>>()?,
        })
    }

    // Even identical bytes at the same timestamp do not belong to two rows.
    // Keep permission to create a missing file, not to replace the new owner's file.
    pub(super) fn displace<'a>(&self, others: impl Iterator<Item = &'a mut Self>) {
        let key = |file: &Evidence| file_key(&file.target);
        let taken: BTreeSet<_> = self.files.iter().map(key).collect();
        for other in others {
            for file in &mut other.files {
                if taken.contains(&key(file)) {
                    file.stamp = None;
                }
            }
        }
    }

    // Only rebase the local manifest, never a path that came from the drawing.
    // The run must still check its fresh plan against every one of these names.
    fn moved(&self, old: &Path, new: &Path) -> Option<Self> {
        let rebase = |path: &Path| {
            // An absolute output can become local when the drawing moves to its folder.
            let relative = path
                .strip_prefix(old)
                .or_else(|_| path.strip_prefix(new))
                .ok()?;
            drawing_target(new, relative.to_str()?).ok()
        };
        let requested = rebase(&self.requested)?;
        let files = self
            .files
            .iter()
            .map(|file| file.moved(rebase(&file.target)?))
            .collect::<Option<_>>()?;
        Some(Self { requested, files })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    row: Row,
    permit: Option<Permit>,
}

impl Saved {
    fn at(entry: &Entry, session: &Session, state: super::State, shared: &Shared) -> Self {
        Self {
            row: entry.at(session, state, shared),
            permit: entry.permit.clone(),
        }
    }

    fn valid(&self, folder: &Path) -> bool {
        self.row.valid()
            && self.permit.as_ref().is_none_or(|permit| {
                super::endings(&self.row.command).is_some_and(|ends| {
                    permit
                        .requested
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| ends.iter().any(|e| ext.eq_ignore_ascii_case(e)))
                }) && stored_name(Some(folder), &permit.requested).as_ref() == Some(&self.row.file)
                    && permit.requested.is_absolute()
                    && !permit.files.is_empty()
                    && permit.files.iter().all(|file| file.target.is_absolute())
            })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    hash: Hash,
    rows: Vec<Saved>,
}

#[derive(Default)]
pub(super) struct Local {
    store: Option<Box<dyn ExportStore>>,
    pub(super) read_only: bool,
    path: Option<PathBuf>,
    previous: Option<Value>,
    recognised: bool,
    recovered: bool,
}

fn not_kept() -> Message {
    Message::new(
        "Export changes could not be kept in the local profile.",
        "Die Änderungen der Ausgaben konnten nicht im lokalen Profil gespeichert werden.",
    )
}

impl Local {
    pub(super) fn folder(&self) -> Option<&Path> {
        self.path.as_deref()?.parent()
    }

    pub(super) fn reset(&mut self) {
        self.path = None;
        self.recovered = false;
        self.previous = None;
        self.recognised = false;
    }

    fn record(&self) -> Option<Record> {
        let record: Record = serde_json::from_value(self.previous.clone()?).ok()?;
        let folder = self.folder()?;
        let mut seen = BTreeSet::new();
        (record.rows.len() <= MAX_ROWS
            && record
                .rows
                .iter()
                .all(|item| item.valid(folder) && seen.insert(item.row.number)))
        .then_some(record)
    }

    fn replace(&mut self, record: Record) -> Result<(), Message> {
        let store = self.store.as_ref().ok_or_else(not_kept)?;
        let path = self.path.as_deref().ok_or_else(not_kept)?;
        let value = serde_json::to_value(record).map_err(|_| not_kept())?;
        if !store.replace(path, self.previous.as_ref(), value.clone()) {
            return Err(not_kept());
        }
        self.previous = Some(value);
        self.recognised = true;
        Ok(())
    }
}

pub(crate) struct Saving {
    pub(crate) conflicts: Vec<String>,
    entries: Vec<Entry>,
    path: Option<PathBuf>,
    previous: Option<Value>,
}

impl Session {
    /// Install before opening a drawing. A trial with an explicit profile may only read it.
    pub fn set_export_store(&mut self, store: Box<dyn ExportStore>, writable: bool) {
        self.exports.local = Local {
            store: Some(store),
            read_only: !writable,
            ..Local::default()
        };
    }

    /// The window brackets commands from its bridge with this, like keeping details.
    pub fn allow_export_storage(&mut self, allowed: bool) -> bool {
        !std::mem::replace(&mut self.exports.local.read_only, !allowed)
    }

    pub(crate) fn has_export_store(&self) -> bool {
        self.exports.local.store.is_some()
    }

    // A recovery copy has the original's base for relative names, not its
    // profile record or permissions. Its first save must check every target.
    pub(crate) fn restore_export_base(&mut self) {
        let local = &mut self.exports.local;
        local.path = self
            .path
            .as_deref()
            .and_then(|path| real_name(path).or_else(|| std::path::absolute(path).ok()));
        local.recovered = true;
    }

    pub(crate) fn recognise_exports(&mut self, bytes: &[u8]) {
        let local = &mut self.exports.local;
        local.path = self.path.as_deref().and_then(|path| start_file(path).ok());
        let (Some(store), Some(path)) = (&local.store, &local.path) else {
            return;
        };
        local.previous = store.get(path);
        let Some(record) = local.record() else { return };
        let hash: Hash = Sha256::digest(bytes).into();
        if record.hash != hash {
            return;
        }
        // Move only a recognised drawing to the front of the local list. The
        // comparison keeps a newer entry from another window intact.
        if !local.read_only
            && let Some(previous) = &local.previous
        {
            store.replace(path, Some(previous), previous.clone());
        }
        local.recognised = true;
        self.exports
            .imported
            .extend(record.rows.iter().map(|item| item.row.number));
        let state = self.history.state_id();
        let current = self.export_state();
        self.exports.entries = record
            .rows
            .into_iter()
            .map(|item| Entry {
                state: (!item.row.stale).then_some(state),
                visible: item.row.visibility(current),
                prints: None,
                row: item.row,
                permit: item.permit,
            })
            .collect();
    }

    // Touch just the changed row. An export made while dirty must not slip into the
    // profile through a later undo followed by an unrelated clean export.
    pub(super) fn store_change(
        &mut self,
        number: u64,
        entry: Option<Entry>,
    ) -> Result<(), Message> {
        let entry = entry.map(|e| Saved::at(&e, self, self.export_state(), &Shared::new(false)));
        let local = &mut self.exports.local;
        if self.history.modified() || local.read_only || !local.recognised {
            return Ok(());
        }
        let mut record = local.record().ok_or_else(not_kept)?;
        let index = record
            .rows
            .iter()
            .position(|saved| saved.row.number == number);
        if let Some(i) = index {
            record.rows.remove(i);
        }
        if let Some(entry) = entry {
            if record.rows.len() >= MAX_ROWS {
                return Err(not_kept());
            }
            if let Some(new) = &entry.permit {
                new.displace(
                    record
                        .rows
                        .iter_mut()
                        .filter_map(|item| item.permit.as_mut()),
                );
            }
            record
                .rows
                .insert(index.unwrap_or(record.rows.len()), entry);
        }
        local.replace(record)
    }

    // Stage changes so a failed save cannot change the active rows or their authority.
    pub(crate) fn prepare_exports(&self, path: &Path, doc: &mut FileDoc) -> Saving {
        let local = &self.exports.local;
        let path = real_name(path);
        let mut entries = self.exports.entries.clone();
        let same = !local.recovered && path.is_some() && local.path == path;
        let mut previous = None;
        if let Some(target) = path.as_deref()
            && !local.read_only
        {
            previous = if same {
                local.previous.clone()
            } else {
                local.store.as_ref().and_then(|store| store.get(target))
            };
        }
        let mut conflicts = Vec::new();
        let mut fixed = BTreeSet::new();
        if !same
            && let (Some(old), Some(new)) = (local.folder(), path.as_deref().and_then(Path::parent))
        {
            // A name kept at the old location can block another move into it.
            loop {
                let mut first = std::collections::BTreeMap::new();
                let mut more = BTreeSet::new();
                for entry in &entries {
                    let number = entry.row.number;
                    let root = if fixed.contains(&number) { old } else { new };
                    if let Some(other) = first.insert(file_key(&root.join(&entry.row.file)), number)
                    {
                        more.extend([other, number]);
                    }
                }
                let count = fixed.len();
                fixed.extend(more);
                if fixed.len() == count {
                    break;
                }
            }
        }
        for entry in &mut entries {
            if local.read_only || path.is_none() {
                entry.permit = None;
            }
            if same {
                continue;
            }
            let Some(folder) = path.as_deref().and_then(Path::parent) else {
                continue;
            };
            if let Some(old) = local.folder() {
                if fixed.contains(&entry.row.number) {
                    let target = old.join(&entry.row.file);
                    entry.row.file = target.to_string_lossy().into_owned();
                    entry.permit = None;
                    conflicts.push(format!("#{}: {}", entry.row.number, entry.row.file));
                    continue;
                }
                entry.permit = entry
                    .permit
                    .as_ref()
                    .and_then(|permit| permit.moved(old, folder));
            }
            if let Some(name) = stored_name(Some(folder), Path::new(&entry.row.file)) {
                entry.row.file = name;
            }
            // Do not retain a permit whose requested name became a link to a
            // different file. It must not invalidate unrelated rows on reopening.
            entry.permit = entry.permit.take().filter(|permit| {
                stored_name(Some(folder), &permit.requested).as_ref() == Some(&entry.row.file)
            });
        }
        self.write_rows(&entries, doc);
        Saving {
            conflicts,
            entries,
            path,
            previous,
        }
    }

    pub(crate) fn saved_exports(&mut self, saving: Saving, bytes: &[u8]) -> Result<(), Message> {
        let state = self.export_state();
        self.exports.entries = saving.entries;
        let local = &mut self.exports.local;
        local.recognised = false;
        local.path = saving.path;
        local.recovered = false;
        local.previous = saving.previous;
        if local.read_only || local.store.is_none() {
            return Ok(());
        }
        let shared = Shared::new(false);
        let rows = self
            .exports
            .entries
            .iter()
            .map(|entry| Saved::at(entry, self, state, &shared))
            .collect();
        self.exports.local.replace(Record {
            hash: Sha256::digest(bytes).into(),
            rows,
        })
    }
}
