//! One restart after losing the device. Never replay a command line or pick a copy by its age.
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use frato_command::{Language, Message, Text};
use frato_session::Session;

use crate::{
    crash,
    graphics::Interface,
    options::Options,
    recovery::{self, Recovery},
};

const STARTED: &str = "FRATOCAD_RESTARTED";
const COPY: &str = "FRATOCAD_RESUME";

/// The child reserves its copy before opening the graphics device. An ordinary
/// start checks this second lock *after* taking the first, so it cannot slip in
/// between the old and new processes. An abandoned file alone reserves nothing.
pub struct Handoff {
    id: String,
    path: PathBuf,
    _lock: File,
    since: Option<Instant>,
}

pub fn reserved(folder: &Path, id: &str) -> bool {
    File::open(folder.join(format!("{id}.restart")))
        .is_ok_and(|f| matches!(f.try_lock_shared(), Err(TryLockError::WouldBlock)))
}

impl Handoff {
    pub fn begin(options: &Options, folder: Option<&Path>) -> Option<Self> {
        if !options.has_person() || std::env::var(STARTED).ok()?.parse::<u64>().is_err() {
            return None;
        }
        let id = std::env::var(COPY).ok()?;
        Self::reserve(folder?, id)
    }

    pub fn reserve(folder: &Path, id: String) -> Option<Self> {
        if !recovery::valid_id(&id) {
            return None;
        }
        let path = folder.join(format!("{id}.restart"));
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .ok()?;
        lock.try_lock().ok()?;
        Some(Self {
            id,
            path,
            _lock: lock,
            since: None,
        })
    }

    /// False means try on another frame. Do not count graphics startup against this wait.
    pub fn poll(
        &mut self,
        now: Instant,
        recovery: &mut Recovery,
        session: &mut Session,
        run: &crash::Note,
    ) -> Result<bool, Message> {
        let since = *self.since.get_or_insert(now);
        if recovery.resume(&self.id, session, run)? {
            return Ok(true);
        }
        if now.duration_since(since) < Duration::from_secs(5) {
            return Ok(false);
        }
        Err(Message::new(
            "The recovery copy is still in use. It has been kept and will be offered at the next start.",
            "Die Sicherungskopie ist noch in Gebrauch. Sie bleibt erhalten. Der nächste Start bietet sie dir an.",
        ))
    }
}

impl Drop for Handoff {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub struct Restart {
    last: Option<u64>,
    profile: Option<PathBuf>,
    graphics: Option<Interface>,
    folder: Option<PathBuf>,
}

fn allowed(last: Option<u64>, now: u64) -> bool {
    last.is_none_or(|then| now.saturating_sub(then) >= 60)
}

impl Restart {
    pub fn for_window(options: &Options) -> Option<Self> {
        options.has_person().then(|| Self {
            last: std::env::var(STARTED).ok().and_then(|s| s.parse().ok()),
            profile: options.profile_folder.clone(),
            graphics: options.graphics,
            folder: options.profile().recovery_folder().map(Path::to_owned),
        })
    }

    pub fn offer(&self, language: Language, saved: bool, id: Option<&str>, file: Option<&Path>) {
        let again = allowed(self.last, crash::now());
        let first = if saved {
            Text::new(
                "The graphics card stopped responding.",
                "Die Grafikkarte antwortet nicht mehr.",
            )
        } else {
            Text::new(
                "The graphics card stopped responding and the latest changes could not be saved.",
                "Die Grafikkarte antwortet nicht mehr und die letzten Änderungen ließen sich nicht sichern.",
            )
        };
        let second = match (saved, id, file) {
            (false, _, _) => Text::new(
                "Check for an older copy after restarting.",
                "Prüfe nach dem Neustart, ob es eine ältere Kopie gibt.",
            ),
            (_, Some(_), _) if !again => Text::new(
                "Your drawing is safe. The next start will offer it to you.",
                "Deine Zeichnung ist gesichert. Der nächste Start bietet sie dir an.",
            ),
            (_, Some(_), _) => Text::new(
                "Your drawing is safe; choose Restart to open the copy.",
                "Deine Zeichnung ist gesichert; mit „Neu starten“ öffnest du die Kopie.",
            ),
            (_, _, Some(_)) if again => Text::new(
                "Restart to reopen your file.",
                "Mit „Neu starten“ öffnest du deine Datei wieder.",
            ),
            _ => Text::new("", ""),
        };
        let mut message = first.get(language).to_owned();
        if !second.get(language).is_empty() {
            message.push(' ');
            message.push_str(second.get(language));
        }
        if !again {
            let help = Text::new(
                "Try --graphics dx12 or --graphics vulkan (see --help).",
                "Versuche --graphics dx12 oder --graphics vulkan (siehe --help).",
            );
            message.push(' ');
            message.push_str(help.get(language));
        }
        if ask(message, language, again)
            && let Err(error) = self.start(language, id, file)
        {
            let failed = Text::new(
                "Cannot restart FratoCAD.",
                "FratoCAD lässt sich nicht neu starten.",
            );
            rfd::MessageDialog::new()
                .set_title("FratoCAD")
                .set_level(rfd::MessageLevel::Error)
                .set_description(format!("{} {error}", failed.get(language)))
                .show();
        }
    }

    fn start(
        &self,
        language: Language,
        id: Option<&str>,
        file: Option<&Path>,
    ) -> std::io::Result<()> {
        let mut next = Command::new(std::env::current_exe()?);
        next.env(STARTED, crash::now().to_string()).env_remove(COPY);
        #[cfg(debug_assertions)]
        next.env_remove("FRATOCAD_LOSE_DEVICE_MS");
        next.arg(match language {
            Language::English => "--english",
            Language::German => "--german",
        });
        if let Some(folder) = &self.profile {
            next.arg("--profile-folder").arg(folder);
        }
        if let Some(graphics) = self.graphics {
            next.arg("--graphics").arg(graphics.key());
        }
        if let Some(id) = id {
            next.env(COPY, id);
        } else if let Some(path) = file {
            next.arg(std::path::absolute(path)?);
        }
        let mut child = next.spawn()?;
        if let (Some(folder), Some(id)) = (&self.folder, id) {
            // Keep the main lock until the child owns the reservation. Never
            // strand the failed process if the child cannot start properly.
            let started = Instant::now();
            while !reserved(folder, id) && started.elapsed() < Duration::from_secs(5) {
                if child.try_wait()?.is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        Ok(())
    }
}

// Keep the native message loop separate: dispatching paint messages on the failed window's
// thread would enter the renderer again.
#[cfg(windows)]
fn ask(message: String, language: Language, again: bool) -> bool {
    let answer = std::thread::Builder::new()
        .name("restart".into())
        .spawn(move || dialog(&message, language, again).unwrap_or(false));
    answer.is_ok_and(|thread| thread.join().unwrap_or(false))
}

#[cfg(windows)]
fn dialog(message: &str, language: Language, again: bool) -> winsafe::AnyResult<bool> {
    use std::{cell::Cell, rc::Rc};
    use winsafe::{co, gui, prelude::*};

    let window = gui::WindowMain::new(gui::WindowMainOpts {
        title: "FratoCAD",
        size: gui::dpi(460, 176),
        style: co::WS::CAPTION | co::WS::SYSMENU,
        ex_style: co::WS_EX::TOPMOST,
        ..Default::default()
    });
    let _words = gui::Label::new(
        &window,
        gui::LabelOpts {
            text: message,
            position: gui::dpi(20, 18),
            size: gui::dpi(420, 106),
            ..Default::default()
        },
    );
    let answer = Rc::new(Cell::new(false));
    let button = |x, label: Text, restart| {
        let button = gui::Button::new(
            &window,
            gui::ButtonOpts {
                text: label.get(language),
                position: gui::dpi(x, 128),
                width: gui::dpi_x(120),
                height: gui::dpi_y(30),
                ..Default::default()
            },
        );
        let view = window.clone();
        let choice = answer.clone();
        button.on().bn_clicked(move || {
            choice.set(restart);
            view.hwnd().DestroyWindow()?;
            Ok(())
        });
        button
    };
    let _restart = again.then(|| button(192, Text::new("Restart", "Neu starten"), true));
    let _exit = button(320, Text::new("Exit", "Beenden"), false);
    window.run_main(None)?;
    Ok(answer.get())
}

#[cfg(not(windows))]
fn ask(message: String, _: Language, _: bool) -> bool {
    eprintln!("fratocad: {message}");
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_restart_per_minute_even_if_the_clock_moves_back() {
        for (then, now, offer) in [
            (None, 0, true),
            (Some(100), 99, false),
            (Some(100), 159, false),
            (Some(100), 160, true),
        ] {
            assert_eq!(allowed(then, now), offer);
        }
    }
}
