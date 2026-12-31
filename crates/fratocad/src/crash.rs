//! What the program notes about itself when it ends by accident, so that somebody can find out why.
//! Spec: `docs/specs/settings.md`, section 3.
//!
//! A note holds the time, the version, the place in the code and the graphics card. It never holds
//! anything of the drawing, a file name or a name of a person, it stays on this computer, and only
//! the user can pass it on. That is why a message made at run time is left out: nobody knows what is
//! in it. A text that is written in the code is taken.

use std::fs;
use std::panic::{PanicHookInfo, set_hook, take_hook};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use frato_command::Message;
use frato_ui::Notice;
use serde::{Deserialize, Serialize};

use crate::recovery::when;
use crate::settings::read_file;

/// Most notes that are kept; the oldest go first.
const MOST: usize = 10;
const LARGEST_FILE: u64 = 1 << 14;
const LONGEST_LINE: usize = 200;

/// The note that the last panic of the main thread has written, and the graphics card.
static WRITTEN: Mutex<Option<PathBuf>> = Mutex::new(None);
static CARD: Mutex<String> = Mutex::new(String::new());

/// What a real one always has is needed to read it: a file without that is none of ours.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// Seconds since 1970: of the crash, or of the start if the program ended without a word.
    pub saved: u64,
    pub version: String,
    /// The place in the code. Without one the program ended with no word at all: a driver that took
    /// it along, a power cut, or somebody who ended it from outside.
    pub place: Option<String>,
    pub reason: Option<String>,
    pub card: String,
    pub process: u32,
    /// The user was asked about it.
    #[serde(default)]
    pub told: bool,
}

impl Note {
    /// What there is to say about this run if it ends without a word.
    pub fn of_this_run(card: String) -> Self {
        Self {
            saved: now(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            card,
            process: std::process::id(),
            ..Self::default()
        }
    }
}

pub fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

/// From now on a panic of this thread leaves a note in `folder`. Those of other threads are caught
/// where the work is waited for, and the program goes on.
pub fn watch(folder: PathBuf) {
    let main = std::thread::current().id();
    let usual = take_hook();
    set_hook(Box::new(move |info| {
        usual(info);
        if std::thread::current().id() != main {
            return;
        }
        // A second panic during emergency saving must not overwrite the first report.
        if let Ok(mut written) = WRITTEN.try_lock()
            && written.is_none()
        {
            *written = write(&folder, &note_of(info));
        }
    }));
}

/// For the note of a crash that is still to come.
pub fn know_card(card: String) {
    if let Ok(mut own) = CARD.try_lock() {
        *own = card;
    }
}

/// The program goes on: a panic was caught, so its note says something that is not true.
pub fn lives() {
    if let Ok(mut written) = WRITTEN.try_lock()
        && let Some(path) = written.take()
    {
        let _ = fs::remove_file(path);
    }
}

fn note_of(info: &PanicHookInfo<'_>) -> Note {
    let place = info
        .location()
        .map(|at| format!("{}:{}", place(at.file()), at.line()));
    let payload = info.payload();
    let made = payload.downcast_ref::<String>().map(String::as_str);
    let reason = match payload.downcast_ref::<&'static str>() {
        Some(text) => Some((*text).to_owned()),
        None => made.and_then(of_graphics),
    };
    let card = CARD.try_lock().map(|card| card.clone());
    Note {
        place,
        reason,
        ..Note::of_this_run(card.unwrap_or_default())
    }
}

/// The kind of an error of the graphics library, without the rest of its message.
fn of_graphics(message: &str) -> Option<String> {
    let kinds = [
        "Validation Error",
        "Out of Memory",
        "Internal Error",
        "device is lost",
    ];
    let rest = message.strip_prefix("wgpu error: ")?;
    let kind = kinds.into_iter().find(|kind| rest.contains(kind));
    Some(format!("wgpu: {}", kind.unwrap_or("error")))
}

/// A source file without the folders of the computer that the program was built on: those hold the
/// name of a person.
fn place(file: &str) -> String {
    let file = file.replace('\\', "/");
    // Behind each of these comes one folder with a number in its name, then the file.
    for mark in ["/registry/src/", "/git/checkouts/", "/rustc/"] {
        if let Some((_, rest)) = file.split_once(mark) {
            return rest.split_once('/').map_or(rest, |(_, file)| file).into();
        }
    }
    if file.starts_with("crates/") {
        return file;
    }
    if let Some((_, rest)) = file.rsplit_once("/crates/") {
        return format!("crates/{rest}");
    }
    file.rsplit('/').next().unwrap_or_default().to_owned()
}

/// Writes a note and takes the oldest away if there are too many. Gives back its file.
pub fn write(folder: &Path, note: &Note) -> Option<PathBuf> {
    fs::create_dir_all(folder).ok()?;
    let path = folder.join(format!("{}-{}.json", note.saved, note.process));
    fs::write(&path, serde_json::to_vec_pretty(note).ok()?).ok()?;
    for (old, _) in all(folder).into_iter().skip(MOST) {
        let _ = fs::remove_file(old);
    }
    Some(path)
}

/// The notes of the folder, the newest first. What is no note is left out.
fn all(folder: &Path) -> Vec<(PathBuf, Note)> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let paths = files.map(|file| file.path());
    let paths = paths.filter(|path| path.extension().is_some_and(|end| end == "json"));
    let read = |path: PathBuf| {
        let bytes = read_file(&path, LARGEST_FILE).ok()?;
        Some((path, serde_json::from_slice(&bytes).ok()?))
    };
    let mut notes: Vec<(PathBuf, Note)> = paths.filter_map(read).collect();
    notes.sort_by_key(|(_, note)| std::cmp::Reverse(note.saved));
    notes
}

pub fn read(folder: &Path) -> Vec<Note> {
    let notes = all(folder).into_iter().take(MOST);
    notes.map(|(_, note)| note).collect()
}

/// A run that ended without a word, unless its panic has left a note already.
pub fn add_silent(folder: &Path, run: Note) {
    let is_known = |note: &Note| note.process == run.process && note.saved >= run.saved;
    if !all(folder).iter().any(|(_, note)| is_known(note)) {
        write(folder, &run);
    }
}

/// The question about a crash that nobody was told of yet. It comes once. A run without a word is not
/// asked about: Windows shutting down looks the same.
pub fn offer(folder: &Path) -> Option<Notice> {
    let fresh = all(folder).into_iter();
    let mut fresh: Vec<_> = fresh
        .filter(|(_, note)| note.place.is_some() && !note.told)
        .collect();
    for (path, note) in &mut fresh {
        note.told = true;
        let bytes = serde_json::to_vec_pretty(note).unwrap_or_default();
        let _ = frato_io_native::write_file(path, &bytes);
    }
    let (_, note) = fresh.into_iter().next()?;
    Some(Notice {
        title: Message::new(
            "The program broke down last time",
            "Das Programm ist beim letzten Mal abgestürzt",
        ),
        said: Message::new(
            "It has noted where that happened: time, version, place in the program and graphics card. \
             Nothing of your drawing is in it, and nothing was sent.",
            "Es hat sich gemerkt, wo das war: Zeit, Version, Stelle im Programm und Grafikkarte. Von \
             deiner Zeichnung steht nichts darin, und nichts wurde verschickt.",
        ),
        text: told(&note),
        is_folded: true,
    })
}

/// A line of a file that anybody can have written.
fn clean(text: &str) -> String {
    let text = text.chars().filter(|c| !c.is_control());
    text.take(LONGEST_LINE).collect()
}

fn told(note: &Note) -> Message {
    let time = when(note.saved);
    let version = clean(&note.version);
    let mut lines = vec![(format!("FratoCAD {version}"), format!("FratoCAD {version}"))];
    match &note.place {
        Some(place) => {
            let place = clean(place);
            lines.push((format!("Time: {}", time.en), format!("Zeit: {}", time.de)));
            lines.push((format!("Place: {place}"), format!("Stelle: {place}")));
        }
        None => lines.push((
            format!("Started: {}, ended without a word", time.en),
            format!("Gestartet: {}, ohne ein Wort beendet", time.de),
        )),
    }
    if let Some(reason) = &note.reason {
        let reason = clean(reason);
        lines.push((format!("Reason: {reason}"), format!("Grund: {reason}")));
    }
    if !note.card.is_empty() {
        let card = clean(&note.card);
        lines.push((format!("Graphics: {card}"), format!("Grafik: {card}")));
    }
    let (en, de): (Vec<_>, Vec<_>) = lines.into_iter().unzip();
    Message::new(en.join("\n"), de.join("\n"))
}

/// Everything about this program and its graphics card that helps to find a fault, with the last notes.
pub fn about(card: &str, notes: &[Note]) -> Notice {
    let version = env!("CARGO_PKG_VERSION");
    let mut text = Message::new(
        format!("FratoCAD {version}\nGraphics: {card}"),
        format!("FratoCAD {version}\nGrafik: {card}"),
    );
    if !notes.is_empty() {
        text.en.push_str("\n\nThe last times it ended by accident");
        text.de
            .push_str("\n\nDie letzten Male, dass es unerwartet endete");
    }
    for note in notes {
        let note = told(note);
        text.en.push_str(&format!("\n\n{}", note.en));
        text.de.push_str(&format!("\n\n{}", note.de));
    }
    Notice {
        title: Message::new("Program and graphics card", "Programm und Grafikkarte"),
        said: Message::new(
            "For somebody who helps you. Nothing is sent; you copy it and pass it on yourself.",
            "Für jemanden, der dir hilft. Nichts wird verschickt; du kopierst es und gibst es selbst weiter.",
        ),
        text,
        is_folded: false,
    }
}

/// Said in a window of Windows, because the own one is gone.
pub fn farewell() -> Message {
    Message::new(
        "FratoCAD has broken down and has to end. If there were changes that were not saved, the next \
         start offers the last copy of them, and shows a note about where it happened.",
        "FratoCAD ist abgestürzt und muss enden. Gab es ungespeicherte Änderungen, bietet der nächste \
         Start die letzte Kopie davon an und zeigt eine Notiz, wo es passiert ist.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_leaves_a_note_without_names_that_is_offered_once() {
        let dir = tempfile::tempdir().unwrap();
        // The hook is that of the whole test program. It counts only for this thread.
        watch(dir.path().to_path_buf());
        know_card("Card 1, Vulkan".into());
        // Caught, and the program goes on: no crash.
        let caught = std::panic::catch_unwind(|| panic!("caught"));
        assert!(caught.is_err());
        assert_eq!(read(dir.path()).len(), 1);
        lives();
        assert!(read(dir.path()).is_empty());
        // On another thread it is none either.
        let other = std::thread::spawn(|| panic!("elsewhere")).join();
        assert!(other.is_err());
        assert!(read(dir.path()).is_empty());

        // A message that was made while running may name a file, and is not kept.
        let file = "Haus Meier.frato";
        let _ = std::panic::catch_unwind(|| panic!("cannot read {file}"));
        // Saving during unwind fails too: the first report must still be the one offered.
        let _ = std::panic::catch_unwind(|| panic!("copy failed"));
        let _ = take_hook();
        let notes = read(dir.path());
        let note = notes.first().unwrap();
        assert_eq!(notes.len(), 1);
        let place = note.place.clone().unwrap_or_default();
        assert!(
            place.starts_with("crates/fratocad/src/crash.rs:"),
            "{place}"
        );
        assert_eq!(
            (note.reason.clone(), note.card.as_str()),
            (None, "Card 1, Vulkan")
        );
        let offered = offer(dir.path()).unwrap();
        assert!(offered.is_folded && offered.text.de.contains(&place));
        assert!(offer(dir.path()).is_none(), "asked twice");
        // The same run found once more by its lock is no second note, another run is.
        add_silent(
            dir.path(),
            Note {
                place: None,
                ..note.clone()
            },
        );
        assert_eq!(read(dir.path()).len(), 1);
        let run = Note {
            process: note.process + 1,
            place: None,
            ..note.clone()
        };
        add_silent(dir.path(), run);
        assert_eq!(read(dir.path()).len(), 2);
        assert!(
            offer(dir.path()).is_none(),
            "shutting Windows down is no crash"
        );
        assert!(about("X", &read(dir.path())).text.de.contains(&place));
    }

    #[test]
    fn the_place_does_not_tell_who_built_the_program() {
        for (file, expected) in [
            (r"crates\frato-ui\src\ui.rs", "crates/frato-ui/src/ui.rs"),
            (
                r"C:\Users\name\.cargo\registry\src\index.crates.io-19\wgpu-30.0.2\src\lib.rs",
                "wgpu-30.0.2/src/lib.rs",
            ),
            (
                "C:/Users/name/.cargo/git/checkouts/solidcore-1a/c78570d/crates/a/src/b.rs",
                "c78570d/crates/a/src/b.rs",
            ),
            (
                "/rustc/abc/library/core/src/option.rs",
                "library/core/src/option.rs",
            ),
            (
                r"C:\Users\name\code\crates\frato-ui\src\ui.rs",
                "crates/frato-ui/src/ui.rs",
            ),
            (r"C:\Users\name\build.rs", "build.rs"),
        ] {
            assert_eq!(place(file), expected);
        }
    }

    #[test]
    fn nonsense_in_the_folder_is_no_note_and_old_ones_go() {
        let dir = tempfile::tempdir().unwrap();
        let nonsense = [
            ("a.json", "[1"),
            ("b.json", "\u{0}"),
            ("c.json", "{}"),
            ("d.json", r#"{"saved": 5, "version": "1"}"#),
            ("e.txt", "{}"),
        ];
        for (name, bytes) in nonsense {
            fs::write(dir.path().join(name), bytes).unwrap();
        }
        assert!(read(dir.path()).is_empty());
        for saved in 1..=13 {
            let place = Some("x\u{1b}[2J\n".repeat(100));
            write(
                dir.path(),
                &Note {
                    saved,
                    place,
                    ..Note::default()
                },
            );
        }
        for (name, bytes) in nonsense {
            let left = fs::read(dir.path().join(name)).unwrap();
            assert_eq!(left, bytes.as_bytes(), "{name} is left alone");
        }
        let kept: Vec<u64> = read(dir.path()).iter().map(|note| note.saved).collect();
        assert_eq!(kept, (4..=13).rev().collect::<Vec<_>>());
        let shown = offer(dir.path()).unwrap().text.de;
        assert!(
            !shown.contains('\u{1b}') && shown.chars().count() < 400,
            "{shown}"
        );
    }
}
