//! The local export record belongs beside recovery copies, not in the drawing
//! or the roaming settings. Never keep a file handle on the replaceable ledger.
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use frato_io_native::{read_file, write_file};
use frato_session::{ExportStore, Session};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::settings::Profile;

const MAX_BYTES: u64 = 4 * 1024 * 1024;
const MAX_DRAWINGS: usize = 200;

pub fn install(session: &mut Session, profile: &Profile, writable: bool) {
    let allowed = writable && profile.may_write();
    if let Some(folder) = profile.export_folder() {
        session.set_export_store(Box::new(Ledger(folder.join("exports.json"))), allowed);
    } else {
        session.allow_export_storage(false);
    }
}

struct Ledger(PathBuf);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    path: PathBuf,
    value: Value,
}

impl Ledger {
    fn read(&self) -> Option<Vec<Item>> {
        match fs::symlink_metadata(&self.0) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Some(Vec::new()),
            Ok(meta) if meta.is_file() && meta.len() <= MAX_BYTES => {}
            _ => return None,
        }
        let bytes = read_file(&self.0, MAX_BYTES).ok()?;
        let items: Vec<Item> = serde_json::from_slice(&bytes).ok()?;
        let mut paths = std::collections::BTreeSet::new();
        if items.len() > MAX_DRAWINGS
            || items.iter().any(|item| {
                !item.path.is_absolute() || !item.value.is_object() || !paths.insert(&item.path)
            })
        {
            return None;
        }
        Some(items)
    }

    fn update(&self, drawing: &Path, previous: Option<&Value>, value: Value) -> Option<()> {
        fs::create_dir_all(self.0.parent()?).ok()?;
        // A separate, stable file: atomic replacement changes the ledger's identity.
        let guard = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.0.with_extension("lock"))
            .ok()?;
        guard.try_lock().ok()?;
        let mut items = self.read()?;
        let old = items.iter().position(|item| item.path == drawing);
        if old.and_then(|i| items.get(i)).map(|item| &item.value) != previous {
            return None;
        }
        if old == Some(0) && previous == Some(&value) {
            return Some(());
        }
        if let Some(index) = old {
            items.remove(index);
        }
        let latest = Item {
            path: drawing.to_owned(),
            value,
        };
        // Count encoded bytes, including surrounding brackets and commas. Stop before
        // dropping the newest item itself; a failed write leaves the old file intact.
        let mut size = serde_json::to_vec(&latest).ok()?.len() + 2;
        if size as u64 > MAX_BYTES {
            return None;
        }
        let mut keep = vec![latest];
        for item in items.into_iter().take(MAX_DRAWINGS - 1) {
            size += serde_json::to_vec(&item).ok()?.len() + 1;
            if size as u64 > MAX_BYTES {
                break;
            }
            keep.push(item);
        }
        write_file(&self.0, &serde_json::to_vec(&keep).ok()?).ok()
    }
}

impl ExportStore for Ledger {
    fn get(&self, drawing: &Path) -> Option<Value> {
        self.read()?
            .into_iter()
            .find(|item| item.path == drawing)
            .map(|item| item.value)
    }

    fn replace(&self, drawing: &Path, previous: Option<&Value>, value: Value) -> bool {
        self.update(drawing, previous, value).is_some()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use frato_command::CommandHost;
    use frato_session::KernelGeometry;
    use serde_json::json;
    use std::sync::Arc;

    fn window(folder: &Path) -> Session {
        let mut session = Session::new(Arc::new(KernelGeometry));
        install(&mut session, &Profile::in_folder(folder, true), true);
        session
    }

    fn beam(s: &mut Session, y: u64) {
        s.execute(
            "beam.create",
            &json!({"start":[0,y,0],"end":[1200,y,0],"width":80,"height":120}),
        )
        .unwrap();
    }

    // A clean edit goes to the profile alone. An unrelated dirty edit must not be
    // published on discard, nor may a stale window overwrite the clean edit.
    #[test]
    fn only_clean_changes_come_back_without_rewriting_the_archive() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let drawing = root.join("roof.frato");
        let path = json!({"path":drawing});
        let mut first = window(root);
        beam(&mut first, 0);
        first.execute("file.save", &path).unwrap();
        let before = fs::read(&drawing).unwrap();
        let mut other = window(root);
        other.execute("file.open", &path).unwrap();
        first
            .execute("list.export", &json!({"path":root.join("parts.csv")}))
            .unwrap();
        assert!(!first.document().modified);
        other
            .execute("list.export", &json!({"path":root.join("older.csv")}))
            .unwrap();
        beam(&mut first, 300);
        first
            .execute("list.export", &json!({"path":root.join("unsaved.csv")}))
            .unwrap();
        first
            .execute("file.open", &json!({"path":drawing,"discard":true}))
            .unwrap();
        let rows = first.exports();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].permitted && !rows[0].stale && rows[0].file == "parts.csv");
        let ledger = root.join("exports.json");
        let saved = fs::read(&ledger).unwrap();
        let mut agent = crate::agents::session(&Profile::in_folder(root, true));
        agent.execute("file.open", &path).unwrap();
        assert!(agent.exports()[0].permitted);
        agent
            .execute("list.export", &json!({"path":root.join("agent.csv")}))
            .unwrap();
        assert!(!agent.exports()[1].permitted);
        assert_eq!(fs::read(&ledger).unwrap(), saved);
        assert!(first.forget_export(rows[0].number).unwrap());
        first.execute("file.open", &path).unwrap();
        assert!(first.exports().is_empty());
        assert_eq!(fs::read(drawing).unwrap(), before);
    }

    // Verify every derived name, not just the requested name. A foreign file can
    // have exactly the length and timestamp of our second CSV.
    #[test]
    fn save_as_checks_all_children_and_an_external_edit_breaks_recognition() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let original = root.join("first.frato");
        let mut s = window(root);
        for (id, group) in [(1, "A"), (2, "B")] {
            beam(&mut s, id * 300);
            s.execute("edit.attributes", &json!({"elements":[id],"group":group}))
                .unwrap();
        }
        let asked = root.join("parts.csv");
        s.execute("list.export", &json!({"path":asked,"each":"group"}))
            .unwrap();
        assert!(!asked.exists());
        s.execute("file.save", &json!({"path":original})).unwrap();
        let file = root.join("parts-B.csv");
        let modified = fs::metadata(&file).unwrap().modified().unwrap();
        for (name, allowed) in [("missing", true), ("same", true), ("changed", false)] {
            let folder = root.join(name);
            fs::create_dir(&folder).unwrap();
            let target = folder.join("parts-B.csv");
            if name != "missing" {
                let mut bytes = fs::read(&file).unwrap();
                if name == "changed" {
                    bytes[0] ^= 1;
                }
                fs::write(&target, bytes).unwrap();
                fs::File::options()
                    .write(true)
                    .open(&target)
                    .unwrap()
                    .set_modified(modified)
                    .unwrap();
            }
            s.execute("file.open", &json!({"path":original})).unwrap();
            let path = json!({"path":folder.join("copy.frato")});
            s.execute("file.save", &path).unwrap();
            s.execute("file.open", &path).unwrap();
            assert_eq!(s.exports()[0].permitted, allowed, "{name}");
        }
        // Replace the archive with another valid version, keeping the rows and document id.
        let format = frato_io_native::Format::new(&[]);
        let mut package = format.load::<Value>(&original).unwrap().package;
        package.document["other_setting"] = json!(true);
        format.save(&original, &package).unwrap();
        let path = json!({"path":original});
        s.execute("file.open", &path).unwrap();
        assert!(s.exports()[0].stale && !s.exports()[0].permitted);
        s.execute("file.save", &path).unwrap();
        s.execute("file.open", &path).unwrap();
        assert!(!s.exports()[0].permitted);
    }

    // Eviction is by use, not path order. Broken or oversized input cannot grant
    // anything or be silently replaced by the next writer.
    #[test]
    fn bounded_ledger_keeps_recent_drawings_and_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = Ledger(dir.path().join("exports.json"));
        let path = |n: usize| dir.path().join(format!("{n}.frato"));
        let items: Vec<_> = (0..MAX_DRAWINGS)
            .map(|i| Item {
                path: path(i),
                value: json!({"i":i}),
            })
            .collect();
        fs::write(&ledger.0, serde_json::to_vec(&items).unwrap()).unwrap();
        let oldest = path(MAX_DRAWINGS - 1);
        let item = ledger.get(&oldest).unwrap();
        assert!(ledger.replace(&oldest, Some(&item), item.clone()));
        let new = path(MAX_DRAWINGS);
        assert!(ledger.replace(&new, None, json!({"i":MAX_DRAWINGS})));
        assert_eq!(ledger.get(&oldest), Some(item));
        assert!(ledger.get(&path(MAX_DRAWINGS - 2)).is_none());
        assert!(ledger.get(&path(0)).is_some());
        assert!(!ledger.replace(&path(1), None, json!({})));
        assert!(!ledger.replace(
            &path(500),
            None,
            json!({"too_large":"x".repeat(MAX_BYTES as usize)})
        ));
        for data in [b"[".to_vec(), vec![b' '; MAX_BYTES as usize + 1]] {
            fs::write(&ledger.0, &data).unwrap();
            assert!(ledger.get(&new).is_none());
            assert!(!ledger.replace(&new, None, json!({})));
            assert_eq!(fs::read(&ledger.0).unwrap(), data);
        }
    }
}
