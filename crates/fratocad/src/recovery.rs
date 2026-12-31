//! Copies of the work in progress, so that a crash or a power cut costs minutes and not the day.
//! Spec: `docs/specs/settings.md`.
//!
//! Every window writes its own set of files into the recovery folder, never next to the user's
//! file: `ID.frato` or `ID.reserve.frato` (the copy), `ID.json` (its name, the file it was a copy of, the time) and
//! `ID.lock`. The window keeps the lock file locked as long as it runs, and the operating system
//! lets go of it when the process ends, however it ends. A start that finds files whose lock it
//! can take knows that their window is gone without having said goodbye, and offers them. A window
//! that is still running keeps its lock, so two windows never take each other's copies.
//! A normal end, a save and a new drawing remove the copy.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use frato_command::{CommandHost, DocumentState, Message};
use frato_session::Session;
use frato_ui::Recovered;
use serde::{Deserialize, Serialize};

use crate::crash::{self, Note};

/// How long the first copy waits after the first change. Whoever has only just begun has nothing yet
/// that could be opened again.
const FIRST: Duration = Duration::from_secs(10);
/// How long a window waits between two copies.
pub const INTERVAL: Duration = Duration::from_secs(120);
/// Most copies one start offers; older ones wait for the next start.
const MOST_OFFERED: usize = 8;
/// Largest description of a copy that is read.
const LARGEST_META: u64 = 64 * 1024;

#[derive(Debug, Serialize, Deserialize)]
struct Meta {
    /// The other name lets us publish the file and its original path together.
    #[serde(default)]
    reserve: bool,
    /// The name of the drawing, if it had one.
    name: Option<String>,
    /// The file it was a copy of.
    original: Option<PathBuf>,
    /// Seconds since 1970.
    saved: u64,
}

/// A copy of a window that is gone.
#[derive(Debug)]
pub struct Found {
    pub id: String,
    pub name: Option<String>,
    pub original: Option<PathBuf>,
    /// Seconds since 1970.
    pub saved: u64,
}

pub struct Recovery {
    folder: PathBuf,
    id: String,
    interval: Duration,
    /// Held as long as the window lives.
    lock: Option<File>,
    /// Keep the lock and the exact original path offered in each question until the answer.
    claimed: BTreeMap<String, (File, Meta)>,
    /// When the next copy may be written; none as long as nothing has changed.
    due: Option<Instant>,
    last_revision: Option<u64>,
    reserve: bool,
    running: Option<Receiver<u64>>,
}

fn missing() -> Message {
    Message::new(
        "Cannot open the recovery copy. Another window may already have it.",
        "Die Sicherungskopie lässt sich nicht öffnen. Vielleicht hat sie schon ein anderes Fenster.",
    )
}

impl Recovery {
    /// Prepares the folder and takes a name for this window's files. Without a folder that can be
    /// written to, there is no recovery and the program works as it did. `run` says what the next start
    /// is to know about this one if it ends without a word.
    pub fn start(folder: &Path, interval: Duration, run: &Note) -> Option<Self> {
        fs::create_dir_all(folder).ok()?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()?
            .subsec_nanos();
        let id = format!("{}-{:x}-{nanos:x}", std::process::id(), crash::now());
        let mut lock = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(folder.join(format!("{id}.lock")))
            .ok()?;
        lock.try_lock().ok()?;
        // Without it there is no note, and that is all.
        let _ = lock.write_all(&serde_json::to_vec(run).unwrap_or_default());
        Some(Self {
            folder: folder.to_path_buf(),
            id,
            interval,
            lock: Some(lock),
            claimed: BTreeMap::new(),
            due: None,
            last_revision: None,
            reserve: false,
            running: None,
        })
    }

    fn path(&self, id: &str, ending: &str) -> PathBuf {
        self.folder.join(format!("{id}.{ending}"))
    }

    fn drawing(&self, id: &str, reserve: bool) -> PathBuf {
        self.path(id, if reserve { "reserve.frato" } else { "frato" })
    }

    /// What is known about windows that are gone without a goodbye, each once. Their locks go, unless a
    /// copy lies beside them.
    pub fn ended(&self) -> Vec<Note> {
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let mut notes = Vec::new();
        for path in entries.map(|entry| entry.path()) {
            let id = path.file_stem().and_then(|stem| stem.to_str());
            let is_lock = path.extension().is_some_and(|end| end == "lock");
            let Some(id) = id.filter(|id| is_lock && *id != self.id) else {
                continue;
            };
            let file = OpenOptions::new().read(true).write(true).open(&path);
            let Some(mut file) = file.ok().filter(|file| file.try_lock().is_ok()) else {
                continue;
            };
            let mut bytes = Vec::new();
            let read = (&mut file).take(LARGEST_META).read_to_end(&mut bytes);
            // An empty one is that of an older version, or its note was read before.
            match (read, serde_json::from_slice(&bytes)) {
                (Ok(0), _) => {}
                (Ok(_), Ok(note)) => notes.push(note),
                // Not ours.
                _ => continue,
            }
            let _ = file.set_len(0);
            drop(file);
            if !self.path(id, "json").exists() {
                let _ = fs::remove_file(&path);
            }
        }
        notes
    }

    /// The restarted window takes over just its own copy. Keep the lock and the file until
    /// the work is saved, replaced by a newer copy or deliberately discarded.
    pub fn resume(&mut self, id: &str, session: &mut Session, run: &Note) -> Result<bool, Message> {
        if !valid_id(id) {
            return Err(missing());
        }
        let lock = match OpenOptions::new().write(true).open(self.path(id, "lock")) {
            Ok(lock) => lock,
            // A Windows sharing violation can prevent even opening the lock file.
            Err(error) if matches!(error.raw_os_error(), Some(32 | 33)) => return Ok(false),
            Err(_) => return Err(missing()),
        };
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(false),
            Err(TryLockError::Error(_)) => return Err(missing()),
        }
        let meta = read_meta(&self.path(id, "json")).ok_or_else(missing)?;
        self.take_over(id, lock, meta, session, run)?;
        Ok(true)
    }

    /// Restore takes the lock already held for the question. On a read error it falls free for a later start.
    pub fn restore(&mut self, id: &str, session: &mut Session, run: &Note) -> Result<(), Message> {
        let (lock, meta) = self.claimed.remove(id).ok_or_else(missing)?;
        self.take_over(id, lock, meta, session, run)
    }

    fn take_over(
        &mut self,
        id: &str,
        mut lock: File,
        meta: Meta,
        session: &mut Session,
        run: &Note,
    ) -> Result<(), Message> {
        session.restore_copy(&self.drawing(id, meta.reserve), meta.original)?;
        // Restore only succeeds over a clean drawing. Its last write may still be on the way.
        self.settle();
        if self.last_revision.is_some() {
            self.remove_copy();
        }
        self.due = None;
        // ended() consumed the old run's note. A later crash belongs to this process.
        if lock.set_len(0).is_ok() {
            let _ = lock.write_all(&serde_json::to_vec(run).unwrap_or_default());
        }
        self.release_lock();
        self.id = id.to_owned();
        self.lock = Some(lock);
        self.reserve = meta.reserve;
        self.last_revision = Some(session.document().revision);
        Ok(())
    }

    pub fn copy_id(&self) -> Option<&str> {
        self.last_revision.map(|_| self.id.as_str())
    }

    /// The copies of windows that are gone, the newest first. Each is held until the question
    /// about it is answered with [`Self::restore`], [`Self::keep`] or [`Self::discard`].
    pub fn found(&mut self) -> Vec<Found> {
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return Vec::new();
        };
        let mut metas: Vec<(String, Meta)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let id = path.file_stem().and_then(|stem| stem.to_str());
            let (Some(id), Some("json")) = (id, path.extension().and_then(|end| end.to_str()))
            else {
                continue;
            };
            // In particular, "ID.reserve" must not pass for an independent owner.
            if !valid_id(id) || id == self.id || self.claimed.contains_key(id) {
                continue;
            }
            let Some(meta) = read_meta(&path) else {
                continue;
            };
            metas.push((id.to_owned(), meta));
        }
        metas.sort_by_key(|(_, meta)| std::cmp::Reverse(meta.saved));
        let mut found = Vec::new();
        for (id, _) in metas {
            if found.len() >= MOST_OFFERED {
                break;
            }
            // The writer may have published a newer version since we sorted the list.
            let Some(claim) = self.claim(&id) else {
                continue;
            };
            if crate::restart::reserved(&self.folder, &id) {
                continue;
            }
            let Some(meta) = read_meta(&self.path(&id, "json")) else {
                continue;
            };
            let copy = self.drawing(&id, meta.reserve);
            if !copy.is_file() {
                continue;
            }
            found.push(Found {
                id: id.clone(),
                name: meta.name.clone(),
                original: meta.original.clone(),
                saved: meta.saved,
            });
            self.claimed.insert(id, (claim, meta));
        }
        found
    }

    /// Takes the lock of a window that is gone. A window that runs still has it.
    fn claim(&self, id: &str) -> Option<File> {
        let file = OpenOptions::new()
            .write(true)
            .open(self.path(id, "lock"))
            .ok();
        match file {
            Some(file) => match file.try_lock() {
                Ok(()) => Some(file),
                Err(TryLockError::WouldBlock | TryLockError::Error(_)) => None,
            },
            // Its lock file is gone: nobody runs.
            None => OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(self.path(id, "lock"))
                .ok()
                .filter(|file| file.try_lock().is_ok()),
        }
    }

    /// A failed window won't answer any more questions. Keep only its own lock
    /// so the new process can offer the other copies even if shutdown is slow.
    pub fn leave_questions(&mut self) {
        self.claimed.clear();
    }

    /// The question stays open for a later start.
    pub fn keep(&mut self, id: &str) {
        self.claimed.remove(id);
    }

    /// The copy is not wanted.
    pub fn discard(&mut self, id: &str) {
        let Some(claim) = self.claimed.remove(id) else {
            return;
        };
        self.erase(id, true);
        drop(claim);
        let _ = fs::remove_file(self.path(id, "lock"));
    }

    /// Makes a copy of the drawing if the time has come and something changed; takes the copy away
    /// if there is nothing unsaved any more. Never waits: the work happens on another thread.
    pub fn tick(&mut self, session: &Session, state: &DocumentState, now: Instant) {
        if let Some(job) = &self.running {
            match job.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(revision) => self.published(revision),
                Err(TryRecvError::Disconnected) => {}
            }
            self.running = None;
        }
        if !state.modified {
            if self.last_revision.is_some() {
                self.remove_copy();
            }
            self.due = None;
            return;
        }
        let due = *self
            .due
            .get_or_insert_with(|| now + FIRST.min(self.interval));
        if self.last_revision == Some(state.revision) || now < due {
            return;
        }
        self.due = Some(now + self.interval);
        let write = self.writer(session, state);
        let (sender, receiver) = channel();
        let spawned = std::thread::Builder::new()
            .name("recovery copy".to_owned())
            .spawn(move || {
                if let Some(revision) = write() {
                    let _ = sender.send(revision);
                }
            });
        if spawned.is_ok() {
            self.running = Some(receiver);
        }
    }

    fn writer(
        &self,
        session: &Session,
        state: &DocumentState,
    ) -> impl FnOnce() -> Option<u64> + Send + 'static + use<> {
        let job = session.copy_job();
        let revision = state.revision;
        let reserve = self.last_revision.is_some() && !self.reserve;
        let copy = self.drawing(&self.id, reserve);
        let meta_path = self.path(&self.id, "json");
        let name = state.path.as_deref().and_then(Path::file_stem);
        let meta = Meta {
            reserve,
            name: name.map(|name| name.to_string_lossy().into_owned()),
            original: state.path.clone(),
            saved: crash::now(),
        };
        move || {
            let bytes = serde_json::to_vec(&meta).ok()?;
            if bytes.len() as u64 > LARGEST_META {
                return None;
            }
            job.write(&copy).ok()?;
            if frato_io_native::write_file(&meta_path, &bytes).is_err() {
                let _ = fs::remove_file(copy);
                return None;
            }
            Some(revision)
        }
    }

    fn published(&mut self, revision: u64) {
        if self.last_revision.replace(revision).is_some() {
            let _ = fs::remove_file(self.drawing(&self.id, self.reserve));
            self.reserve = !self.reserve;
        }
    }

    /// After the event loop fails, never run normal cleanup, even if the last write fails.
    pub fn rescue(&mut self, session: &Session) -> bool {
        self.settle();
        let state = session.document();
        if !state.modified || self.last_revision == Some(state.revision) {
            return true;
        }
        let Some(revision) = self.writer(session, &state)() else {
            return false;
        };
        self.published(revision);
        true
    }

    /// How long until the next look at the drawing is worth it.
    pub fn next_look(&self, now: Instant) -> Duration {
        let rest = self.due.map(|due| due.saturating_duration_since(now));
        rest.unwrap_or_default().max(Duration::from_secs(1))
    }

    /// Only under the id's lock. A crash can leave both names after publication.
    /// Never follow the original path, or delete a fallback if publication is incomplete.
    fn erase(&self, id: &str, discard_empty: bool) {
        let description = self.path(id, "json");
        let Some(meta) = read_meta(&description) else {
            return;
        };
        let current = self.drawing(id, meta.reserve);
        let Ok(file) = current.symlink_metadata() else {
            return;
        };
        if !file.is_file() || (file.len() == 0 && !discard_empty) {
            return;
        }
        // Delete can dismiss an empty offer, but that is no proof that the other file was superseded.
        if file.len() > 0 {
            let _ = fs::remove_file(self.drawing(id, !meta.reserve));
        }
        if fs::remove_file(current).is_ok() {
            let _ = fs::remove_file(description);
        }
    }

    fn remove_copy(&mut self) {
        self.erase(&self.id, false);
        self.last_revision = None;
        self.reserve = false;
    }

    /// Waits for a copy that is being written.
    pub(crate) fn settle(&mut self) {
        if let Some(job) = self.running.take()
            && let Ok(revision) = job.recv()
        {
            self.published(revision);
        }
    }

    /// The normal end: nothing of this window stays.
    pub fn finish(&mut self) {
        self.settle();
        self.remove_copy();
        self.release_lock();
    }

    fn release_lock(&mut self) {
        self.lock = None;
        let _ = fs::remove_file(self.path(&self.id, "lock"));
    }
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

fn read_meta(path: &Path) -> Option<Meta> {
    let file = File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(LARGEST_META).read_to_end(&mut bytes).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// A time in the words of each language, in the time zone of the computer.
pub fn when(seconds: u64) -> Message {
    let stamp = i64::try_from(seconds)
        .ok()
        .and_then(|seconds| jiff::Timestamp::from_second(seconds).ok());
    let Some(stamp) = stamp else {
        return Message::new("an unknown time", "unbekannter Zeit");
    };
    let zoned = stamp.to_zoned_datetime(jiff::tz::TimeZone::system());
    Message::new(
        zoned.strftime("%Y-%m-%d %H:%M").to_string(),
        zoned.strftime("%d.%m.%Y um %H:%M Uhr").to_string(),
    )
}

/// What the window asks about a copy.
pub fn offer(found: &Found) -> Recovered {
    Recovered {
        id: found.id.clone(),
        name: found.name.clone(),
        when: when(found.saved),
        original: found.original.clone(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use frato_command::CommandHost;
    use frato_session::KernelGeometry;

    use super::*;

    fn drawing() -> Session {
        let mut session = Session::new(Arc::new(KernelGeometry));
        assert!(crate::truss::build(&mut session).is_ok());
        session
    }

    fn files(folder: &Path) -> Vec<String> {
        let names = fs::read_dir(folder).into_iter().flatten().flatten();
        let mut names: Vec<String> = names
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn ends(files: &[String], ending: &str) -> usize {
        files.iter().filter(|name| name.ends_with(ending)).count()
    }

    #[test]
    fn after_a_crash_the_copy_is_offered_once_and_a_running_window_keeps_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let session = drawing();
        let mut state = session.document();
        assert!(state.modified);
        let run = Note {
            process: 7,
            ..Note::default()
        };
        let mut first = Recovery::start(dir.path(), INTERVAL, &run).unwrap();
        // The first copy comes ten seconds after the first change, however long the window was open,
        // the next one two minutes later. The seconds, whether something changed since the last tick,
        // and whether a copy is written then.
        let start = Instant::now() + INTERVAL * 3;
        for (seconds, is_new, is_written) in [
            (0, true, false),
            (9, true, false),
            (10, false, true),
            (60, true, false),
            (129, false, false),
            (130, false, true),
        ] {
            state.revision += u64::from(is_new);
            first.tick(&session, &state, start + Duration::from_secs(seconds));
            assert_eq!(first.running.is_some(), is_written, "{seconds} s");
            first.settle();
        }
        assert_eq!(ends(&files(dir.path()), ".frato"), 1);

        // The second window starts while the first one runs: it takes nothing.
        let own = Note::default();
        let mut second = Recovery::start(dir.path(), INTERVAL, &own).unwrap();
        assert!(second.ended().is_empty() && second.found().is_empty());
        // The first ends without goodbye: the operating system lets go of its lock.
        first.lock = None;
        assert_eq!(second.ended(), [run]);
        let foreign = dir.path().join("foreign.lock");
        fs::write(&foreign, "{}").unwrap();
        assert!(
            second.ended().is_empty(),
            "told once, and `{{}}` is no note"
        );
        assert_eq!(fs::read(&foreign).unwrap(), b"{}", "left alone");
        fs::remove_file(&foreign).unwrap();
        let found = second.found();
        assert_eq!(found.len(), 1);

        // A third window that starts while the question is open does not ask the same again.
        let mut third = Recovery::start(dir.path(), INTERVAL, &own).unwrap();
        assert!(third.found().is_empty());
        let id = found[0].id.clone();
        second.keep(&id);
        assert_eq!(
            third.found().len(),
            1,
            "after Later the next start asks again"
        );
        // The second publication completed, but the first name was not yet removed.
        fs::copy(first.drawing(&id, true), first.drawing(&id, false)).unwrap();
        third.discard(&id);
        // Only the locks of the two windows that still run remain.
        assert_eq!(files(dir.path()).len(), 2);
    }

    #[test]
    fn restore_keeps_a_claimed_copy_until_it_is_replaced_saved_or_discarded() {
        use serde_json::json;

        for end in ["save", "discard", "unreadable"] {
            let dir = tempfile::tempdir().unwrap();
            let folder = dir.path().join("copies");
            let start = || Recovery::start(&folder, INTERVAL, &Note::default()).unwrap();
            let blank = || Session::new(Arc::new(KernelGeometry));
            let mut session = blank();
            let original = dir.path().join("original.frato");
            session
                .execute("file.save", &json!({"path":original}))
                .unwrap();
            let beam = json!({"start":[0,0,0], "end":[1000,0,0], "width":80, "height":160});
            session.execute("beam.create", &beam).unwrap();
            let mut first = start();
            assert!(first.rescue(&session));
            let id = first.copy_id().unwrap().to_owned();
            let old = first.drawing(&id, false);
            drop(first);

            let mut other = start();
            let mut window = start();
            assert_eq!(window.found().len(), 1);
            assert!(other.found().is_empty());
            if end == "unreadable" {
                fs::write(&old, b"broken").unwrap();
                let mut empty = blank();
                assert!(window.restore(&id, &mut empty, &Note::default()).is_err());
                assert!(empty.elements().is_empty());
                assert_eq!(other.found().len(), 1);
                assert_eq!(fs::read(old).unwrap(), b"broken");
                continue;
            }

            // Twice the process dies just after Restore, without a tick or a rescue.
            for _ in 0..2 {
                let mut again = blank();
                window.restore(&id, &mut again, &Note::default()).unwrap();
                assert_eq!(again.elements().len(), 1);
                assert!(again.document().modified);
                assert!(other.found().is_empty());
                other.discard(&id);
                drop(window);
                window = start();
                let found = window.found();
                assert_eq!(found.len(), 1);
                assert_eq!(found[0].id, id);
            }

            let mut again = blank();
            window.restore(&id, &mut again, &Note::default()).unwrap();
            let second = json!({"start":[0,300,0], "end":[2000,300,0], "width":80, "height":160});
            again.execute("beam.create", &second).unwrap();
            let now = Instant::now();
            window.tick(&again, &again.document(), now);
            window.tick(&again, &again.document(), now + INTERVAL);
            window.settle();
            assert!(!old.exists());
            assert_eq!(ends(&files(&folder), ".frato"), 1);
            assert_eq!(ends(&files(&folder), ".json"), 1);
            drop(window);

            // The replacement is the reserve file. Restore that too, then save or discard.
            let mut last = start();
            assert_eq!(last.found().len(), 1);
            let mut restored = blank();
            last.restore(&id, &mut restored, &Note::default()).unwrap();
            assert_eq!(restored.elements().len(), 2);
            assert_eq!(restored.document().path.as_ref(), Some(&original));
            if end == "save" {
                restored.execute("file.save", &json!({})).unwrap();
            } else {
                restored
                    .execute("file.new", &json!({"discard": true}))
                    .unwrap();
            }
            last.tick(&restored, &restored.document(), Instant::now());
            drop(last);
            assert!(start().found().is_empty(), "{end}");
            assert_eq!(ends(&files(&folder), ".frato"), 0);
        }
    }

    #[test]
    fn delete_stops_offering_an_empty_copy_without_erasing_a_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let start = || Recovery::start(dir.path(), INTERVAL, &Note::default()).unwrap();
        let mut first = start();
        assert!(first.rescue(&drawing()));
        let id = first.copy_id().unwrap().to_owned();
        let empty = first.drawing(&id, false);
        let fallback = first.drawing(&id, true);
        fs::rename(&empty, &fallback).unwrap();
        fs::write(&empty, b"").unwrap();
        let content = fs::read(&fallback).unwrap();
        drop(first);

        let mut window = start();
        assert_eq!(window.found().len(), 1);
        let mut blank = Session::new(Arc::new(KernelGeometry));
        assert!(window.restore(&id, &mut blank, &Note::default()).is_err());
        assert_eq!(window.found().len(), 1);
        window.discard(&id);
        assert!(start().found().is_empty());
        assert!(!empty.exists());
        assert_eq!(fs::read(fallback).unwrap(), content);
    }

    #[test]
    fn a_save_a_new_drawing_and_a_normal_end_leave_no_copy() {
        let dir = tempfile::tempdir().unwrap();
        let session = drawing();
        let mut state = session.document();
        let mut window = Recovery::start(dir.path(), INTERVAL, &Note::default()).unwrap();
        window.tick(&session, &state, Instant::now());
        window.tick(&session, &state, Instant::now() + INTERVAL * 2);
        window.settle();
        assert_eq!(ends(&files(dir.path()), ".frato"), 1);
        // Nothing changed since: no second copy is started.
        window.tick(&session, &state, Instant::now() + INTERVAL * 4);
        assert!(window.running.is_none());
        // Both names remain if the process died just after publication.
        fs::copy(
            window.drawing(&window.id, false),
            window.drawing(&window.id, true),
        )
        .unwrap();
        // The work is saved.
        state.modified = false;
        window.tick(&session, &state, Instant::now() + INTERVAL * 4);
        assert_eq!(files(dir.path()).len(), 1, "only the lock");
        state.modified = true;
        state.revision += 1;
        window.tick(&session, &state, Instant::now() + INTERVAL * 6);
        window.tick(&session, &state, Instant::now() + INTERVAL * 7);
        assert!(window.running.is_some());
        window.finish();
        assert!(files(dir.path()).is_empty());
    }
}
