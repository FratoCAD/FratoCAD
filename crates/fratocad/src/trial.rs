//! Notes that the patterns of the materials are being tried. Some drivers do not refuse a shader but lose the
//! device or end the program, and nothing can answer that while it runs. So the attempt is written down before it
//! and struck out after the first good pictures; the next start knows. Spec: `docs/specs/viewport.md`.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use eframe::wgpu::{AdapterInfo, Backend, Device, PollType};
use frato_command::Message;
use serde::{Deserialize, Serialize};

use crate::graphics;

/// So many pictures of the model have to reach the window.
const ENOUGH: u32 = 10;
/// How long the card may take to finish them.
const PATIENCE: Duration = Duration::from_secs(2);
/// No note is larger, in bytes.
const LARGEST: u64 = 4096;

/// What was tried: a new version of the program or of the driver may do better.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Note {
    version: String,
    /// With driver and interface.
    card: String,
    /// The user knows.
    #[serde(default)]
    told: bool,
}

/// What an attempt has left behind.
#[derive(Debug, Clone, Copy)]
enum Left<'a> {
    Nothing,
    /// A window that is still open holds it, so nothing has failed yet.
    Held,
    Note(&'a Note),
}

/// Whether the patterns are drawn.
fn draws_patterns(left: Left<'_>, version: &str, card: &str) -> bool {
    match left {
        Left::Nothing | Left::Held => true,
        Left::Note(note) => note.version != version || note.card != card,
    }
}

/// How this window stands to the patterns.
#[derive(Debug, Default)]
pub enum Trial {
    /// They are good, or nobody can note anything.
    #[default]
    Over,
    Running {
        /// Locked as long as it is held, and Windows lets go of it when the program ends, however that is.
        file: File,
        path: PathBuf,
        pictures: u32,
    },
    /// The last attempt went wrong, so there are none this time.
    Plain,
}

fn path_of(folder: &Path, backend: Backend) -> PathBuf {
    folder.join(format!("patterns-tried-{}.json", backend.to_str()))
}

fn open(path: &Path, creates: bool) -> Option<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(creates);
    options.truncate(false).open(path).ok()
}

fn read(file: &mut File) -> Option<Note> {
    let mut bytes = Vec::new();
    file.take(LARGEST).read_to_end(&mut bytes).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// On the disk before the driver gets the shader, which may take the whole computer along.
fn write(file: &mut File, note: &Note) -> std::io::Result<()> {
    file.set_len(0)?;
    file.rewind()?;
    file.write_all(&serde_json::to_vec(note)?)?;
    file.sync_all()
}

/// Empties it as long as it is held, so that whoever opens it in between finds nothing.
fn strike_out(file: &File, path: &Path) {
    let _ = file.set_len(0);
    let _ = fs::remove_file(path);
}

impl Trial {
    /// Looks for a failed attempt and else notes a new one, and says what the user has to know. Without a folder that
    /// can be written to, the patterns are drawn as if there were no notes.
    pub fn begin(folder: Option<&Path>, info: &AdapterInfo) -> (Self, Option<Message>) {
        let version = env!("CARGO_PKG_VERSION");
        Self::with(folder, info.backend, version, &graphics::describe(info))
    }

    fn with(
        folder: Option<&Path>,
        backend: Backend,
        version: &str,
        card: &str,
    ) -> (Self, Option<Message>) {
        let over = (Self::Over, None);
        let Some(path) = folder.map(|folder| path_of(folder, backend)) else {
            return over;
        };
        let _ = path.parent().map(fs::create_dir_all);
        let Some(mut file) = open(&path, true) else {
            return over;
        };
        let is_free = match file.try_lock() {
            Ok(()) => true,
            Err(TryLockError::WouldBlock) => false,
            Err(TryLockError::Error(_)) => return over,
        };
        let note = is_free.then(|| read(&mut file)).flatten();
        let left = match &note {
            _ if !is_free => Left::Held,
            Some(note) => Left::Note(note),
            None => Left::Nothing,
        };
        if draws_patterns(left, version, card) {
            if !is_free {
                return over;
            }
            let new = Note {
                version: version.to_owned(),
                card: card.to_owned(),
                told: false,
            };
            if write(&mut file, &new).is_err() {
                strike_out(&file, &path);
                return over;
            }
            let running = Self::Running {
                file,
                path,
                pictures: 0,
            };
            return (running, None);
        }
        let new = note
            .filter(|note| !note.told)
            .map(|note| Note { told: true, ..note });
        if let Some(new) = &new {
            let _ = write(&mut file, new);
        }
        (Self::Plain, new.map(|_| failed()))
    }

    pub fn is_plain(&self) -> bool {
        matches!(self, Self::Plain)
    }

    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }

    /// Call it before each picture of the window; `is_drawn` says whether the last one showed the model.
    pub fn go_on(&mut self, is_drawn: bool, card: &Card) {
        if let Self::Running { pictures, .. } = self {
            *pictures += u32::from(is_drawn);
            if *pictures >= ENOUGH {
                self.end(card);
            }
        }
    }

    /// Strikes the note out if the card is still well. Also for a window that is closed early, but not for one that
    /// breaks down.
    pub fn end(&mut self, card: &Card) {
        if let Self::Running { file, path, .. } = self
            && card.is_well()
        {
            strike_out(file, path);
            *self = Self::Over;
        }
    }
}

/// Lets the next start try again. An attempt that is still running in a window stays. Whether there was a note.
pub fn forget(folder: &Path) -> bool {
    [Backend::Dx12, Backend::Vulkan]
        .map(|backend| {
            let path = path_of(folder, backend);
            let file = open(&path, false).filter(|file| file.try_lock().is_ok());
            file.is_some_and(|file| {
                strike_out(&file, &path);
                true
            })
        })
        .contains(&true)
}

/// The graphics device of the window, which can get lost without an error that anybody hears of.
pub struct Card {
    device: Device,
    loss: Arc<Loss>,
}

struct Loss {
    first: OnceLock<String>,
    window: egui::Context,
}

impl Loss {
    fn report(&self, reason: String) {
        if self.first.set(reason).is_ok() {
            // The driver can call us while holding a lock that painting needs.
            let window = self.window.clone();
            let _ = std::thread::Builder::new()
                .name("wake window".to_owned())
                .spawn(move || window.request_repaint());
        }
    }
}

impl Card {
    pub fn watch(device: &Device, window: &egui::Context) -> Self {
        let loss = Arc::new(Loss {
            first: OnceLock::new(),
            window: window.clone(),
        });
        let weak = Arc::downgrade(&loss);
        device.set_device_lost_callback(move |reason, message| {
            if let Some(loss) = weak.upgrade() {
                loss.report(format!("{reason:?}: {message}"));
            }
        });
        #[cfg(debug_assertions)]
        if let Some(ms) = std::env::var("FRATOCAD_LOSE_DEVICE_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
        {
            let weak = Arc::downgrade(&loss);
            let _ = std::thread::Builder::new().spawn(move || {
                std::thread::sleep(Duration::from_millis(ms));
                if let Some(loss) = weak.upgrade() {
                    loss.report("device lost".to_owned());
                }
            });
        }
        Self {
            device: device.clone(),
            loss,
        }
    }

    pub fn reason(&self) -> Option<&str> {
        self.loss.first.get().map(String::as_str)
    }

    /// Waits until it has drawn all it was given. Only then the library says that a device is lost.
    fn is_well(&self) -> bool {
        let wait = PollType::Wait {
            submission_index: None,
            timeout: Some(PATIENCE),
        };
        self.device.poll(wait).is_ok() && self.reason().is_none()
    }
}

fn failed() -> Message {
    Message::new(
        "The patterns of the materials are off, because the last start with them failed on this graphics card. To \
         try again, type graphics and choose an interface, the same one if you like, and start the program again.",
        "Die Muster der Materialien sind aus, weil der letzte Start damit auf dieser Grafikkarte gescheitert ist. \
         Zum erneuten Versuch gib grafik ein, wähle eine Schnittstelle, gern dieselbe, und starte das Programm neu.",
    )
}

pub fn tried_again() -> Message {
    Message::new(
        "The next start of the program tries the patterns of the materials again.",
        "Der nächste Start des Programms versucht es wieder mit den Mustern der Materialien.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_failed_attempt_of_the_same_program_on_the_same_card_takes_the_patterns_away() {
        let note = |version: &str, card: &str| Note {
            version: version.to_owned(),
            card: card.to_owned(),
            told: true,
        };
        let same = note("0.7.0", "Card, driver 1, Vulkan");
        let older = note("0.6.0", "Card, driver 1, Vulkan");
        let other_driver = note("0.7.0", "Card, driver 2, Vulkan");
        let other_card = note("0.7.0", "Other, driver 1, Vulkan");
        let other_interface = note("0.7.0", "Card, driver 1, Direct3D 12");
        for (left, expected) in [
            (Left::Nothing, true),
            (Left::Held, true),
            (Left::Note(&same), false),
            (Left::Note(&older), true),
            (Left::Note(&other_driver), true),
            (Left::Note(&other_card), true),
            (Left::Note(&other_interface), true),
        ] {
            let found = draws_patterns(left, "0.7.0", "Card, driver 1, Vulkan");
            assert_eq!(found, expected, "{left:?}");
        }
    }

    /// Windows one after the other in one folder, as the files make them see each other.
    #[test]
    fn an_attempt_counts_as_failed_once_its_window_is_gone_and_until_somebody_wants_to_try_again() {
        let folder = tempfile::tempdir().unwrap();
        let start = || Trial::with(Some(folder.path()), Backend::Vulkan, "1", "Card");
        let (first, said) = start();
        assert!(first.is_running() && said.is_none());
        // It is still open, so the second draws them, has no note, and nobody can take that of the first.
        assert!(matches!(start(), (Trial::Over, None)));
        assert!(!forget(folder.path()));
        // It ends without a word.
        drop(first);
        let (second, said) = start();
        assert!(second.is_plain() && said.is_some());
        let (third, said) = start();
        assert!(third.is_plain() && said.is_none(), "said once");
        assert!(forget(folder.path()));
        assert!(start().0.is_running());
        // What is no note of ours, and a folder that is a file.
        let path = path_of(folder.path(), Backend::Vulkan);
        fs::write(&path, "{").unwrap();
        assert!(start().0.is_running());
        assert!(matches!(
            Trial::with(Some(&path), Backend::Vulkan, "1", "Card"),
            (Trial::Over, None)
        ));
    }
}
