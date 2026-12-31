//! Lets Windows open `.frato` files with this program, for the current user. The installer writes the same
//! entries (`xtask/src/msi_package.rs`). What another program or the installer has written is never changed: only
//! entries with a mark of our own are, and only as long as they say what the mark says.

use std::path::Path;

use frato_command::{
    Choice, CommandGroup, CommandSpec, Fallback, Language, Message, ParamKind, ParamSpec, Text,
};
use frato_ui::{SettingControl, SettingGroup, SettingRow};
use serde_json::{Value, json};
use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE};

const CLASSES: &str = "Software\\Classes";
const EXTENSION: &str = ".frato";
const DOCUMENT: &str = "FratoCAD.Document";
/// This value of a class holds the command that we have written there ourselves.
const MARK: &str = "FratoCAD.Portable";
const PRODUCT: &str = "FratoCAD";
const NAME: Text = Text::new("FratoCAD model", "FratoCAD-Modell");
const OPENS: Text = Text::new("Open with FratoCAD", "Mit FratoCAD öffnen");
/// The user's own answer to "Open with".
const OWN_CHOICE: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.frato\\UserChoice";

const OPEN: &str = "open";
const ON: &str = "on";
const OFF: &str = "off";
static ANSWERS: [Choice; 2] = [
    Choice {
        key: ON,
        label: Text::new("with this program", "mit diesem Programm"),
        also: &["an", "ja", "yes"],
    },
    Choice {
        key: OFF,
        label: Text::new("not at all", "gar nicht"),
        also: &["aus", "nein", "no"],
    },
];

pub const COMMAND: CommandSpec = CommandSpec {
    id: "settings.file_type",
    word: Text::new("filetype", "dateityp"),
    label: Text::new("A double click opens .frato", "Doppelklick öffnet .frato"),
    help: Text::new(
        "Windows opens .frato files with this program and shows them with its icon, for the current user only. \
         Entries of the installer or of another program stay as they are.",
        "Windows öffnet .frato-Dateien mit diesem Programm und zeigt sie mit seinem Symbol, nur für den angemeldeten \
         Benutzer. Was die Installation oder ein anderes Programm eingetragen hat, bleibt, wie es ist.",
    ),
    group: CommandGroup::File,
    shortcut: None,
    params: &[ParamSpec {
        name: OPEN,
        label: Text::new("Open", "Öffnen"),
        kind: ParamKind::Choice(&ANSWERS),
        fallback: Fallback::Text(ON),
    }],
};

/// Who opens `.frato` files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Nobody,
    /// This program, by an entry of our own.
    Here,
    /// The same, but for a program in another folder. This is its command.
    Elsewhere(String),
    /// The installer or another program.
    Others,
}

/// The entries for one program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileType {
    /// Below `HKEY_CURRENT_USER`.
    classes: String,
    /// Where the user's own answer to "Open with" stands, there as well. Nobody writes to it here.
    choice: String,
    /// How Windows starts the program with a file.
    command: String,
    /// The file name of the program.
    exe: String,
    icon: String,
}

impl FileType {
    /// `classes` is another place than the real one, for checks. None if nobody knows where the program is.
    pub fn of_this_program(classes: Option<&str>) -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        match classes {
            Some(classes) => Self::for_checks(classes, &exe),
            None => Self::new((CLASSES, OWN_CHOICE), &exe),
        }
    }

    fn for_checks(classes: &str, program: &Path) -> Option<Self> {
        Self::new((classes, &format!("{classes}\\UserChoice")), program)
    }

    fn new((classes, choice): (&str, &str), program: &Path) -> Option<Self> {
        let path = program.to_str()?;
        Some(Self {
            classes: classes.to_owned(),
            choice: choice.to_owned(),
            command: format!("\"{path}\" \"%1\""),
            exe: program.file_name()?.to_str()?.to_owned(),
            // The picture of a drawing is in the program under this number, see `build.rs`.
            icon: format!("\"{path}\",-2"),
        })
    }

    fn key(&self, path: &str) -> String {
        format!("{}\\{path}", self.classes)
    }

    /// A value that is there and not empty; the one without a name has the name "".
    fn read(&self, path: &str, name: &str) -> Option<String> {
        value_of(CURRENT_USER, &self.key(path), name)
    }

    fn command_of(&self, class: &str) -> Option<String> {
        self.read(&format!("{class}\\shell\\open\\command"), "")
    }

    /// The command that we have written to this class, if it still says so.
    fn own_command(&self, class: &str) -> Option<String> {
        let mark = self.read(class, MARK);
        mark.filter(|mark| self.command_of(class).as_ref() == Some(mark))
    }

    pub fn state(&self) -> State {
        // What the user has answered under "Open with" goes before every entry.
        let chosen = value_of(CURRENT_USER, &self.choice, "ProgId");
        if chosen.is_some_and(|chosen| chosen != DOCUMENT) {
            return State::Others;
        }
        let own = self.own_command(DOCUMENT);
        let is_foreign = own.is_none() && self.command_of(DOCUMENT).is_some();
        match (self.read(EXTENSION, ""), own) {
            (Some(class), Some(own)) if class == DOCUMENT => {
                if own == self.command {
                    State::Here
                } else {
                    State::Elsewhere(own)
                }
            }
            (Some(_), _) => State::Others,
            (None, _) if is_foreign || self.is_for_all_users() => State::Others,
            (None, _) => State::Nobody,
        }
    }

    fn is_for_all_users(&self) -> bool {
        let key = self.key(EXTENSION);
        self.classes == CLASSES && value_of(LOCAL_MACHINE, &key, "").is_some()
    }

    /// Lets a double click on a `.frato` file open this program.
    pub fn register(&self, language: Language) -> Result<Message, Message> {
        match self.state() {
            State::Here => return Ok(entered()),
            State::Others => return Err(about_others()),
            State::Elsewhere(_) | State::Nobody => {}
        }
        let done = self.take_back().and_then(|_| self.write(language));
        if done.is_err() {
            // Half of it is worse than nothing.
            let _ = self.take_back();
        }
        done.map(|()| entered()).map_err(|error| failed(&error))
    }

    fn write(&self, language: Language) -> windows_registry::Result<()> {
        let set = |path: &str, name: &str, value: &str| {
            CURRENT_USER.create(self.key(path))?.set_string(name, value)
        };
        let opens = OPENS.get(language);
        set(DOCUMENT, MARK, &self.command)?;
        set(DOCUMENT, "", NAME.get(language))?;
        set(&format!("{DOCUMENT}\\DefaultIcon"), "", &self.icon)?;
        set(&format!("{DOCUMENT}\\shell\\open"), "", opens)?;
        let command = format!("{DOCUMENT}\\shell\\open\\command");
        set(&command, "", &self.command)?;
        // Windows makes this one itself when somebody chooses the program under "Open with".
        let application = format!("Applications\\{}", self.exe);
        if self.command_of(&application).is_none() {
            set(&application, MARK, &self.command)?;
            set(&application, "FriendlyAppName", PRODUCT)?;
            set(&format!("{application}\\shell\\open"), "", opens)?;
            let command = format!("{application}\\shell\\open\\command");
            set(&command, "", &self.command)?;
        }
        // The last one, so that no file is given to half an entry.
        set(EXTENSION, "", DOCUMENT)
    }

    /// Takes back what [`Self::register`] has written, also for a program in another folder, whoever opens the files
    /// now, and says what stays.
    pub fn unregister(&self) -> Result<Message, Message> {
        let was_there = self.take_back().map_err(|error| failed(&error))?;
        match (was_there, self.state()) {
            (true, State::Others) => Ok(taken_back_beside_others()),
            (true, _) => Ok(taken_back()),
            (false, State::Others) => Err(about_others()),
            (false, _) => Ok(nothing_there()),
        }
    }

    /// Returns whether there was anything of ours.
    fn take_back(&self) -> windows_registry::Result<bool> {
        let Some(command) = self.read(DOCUMENT, MARK) else {
            return Ok(false);
        };
        let exe = command.trim_start_matches('"').split('"').next();
        let exe = exe.and_then(|path| Path::new(path).file_name()?.to_str());
        let application = format!("Applications\\{}", exe.unwrap_or(&self.exe));
        if self.own_command(&application).is_some() {
            self.remove_class(&application, &["FriendlyAppName", MARK], &command)?;
            self.prune("Applications")?;
        }
        if self.own_command(DOCUMENT).is_none() {
            // The installer wrote over it. Only the mark is still ours.
            self.remove_value(DOCUMENT, MARK)?;
            return Ok(true);
        }
        if self.read(EXTENSION, "").as_deref() == Some(DOCUMENT) {
            self.remove_value(EXTENSION, "")?;
        }
        self.prune(EXTENSION)?;
        self.remove_class(DOCUMENT, &["", MARK], &command)?;
        Ok(true)
    }

    /// Our values of a class, and then the keys in which nothing else is left.
    fn remove_class(
        &self,
        class: &str,
        names: &[&str],
        command: &str,
    ) -> windows_registry::Result<()> {
        let command_key = format!("{class}\\shell\\open\\command");
        if self.read(&command_key, "").as_deref() == Some(command) {
            self.remove_value(&command_key, "")?;
        }
        for part in ["shell\\open", "DefaultIcon"] {
            self.remove_value(&format!("{class}\\{part}"), "")?;
        }
        for name in names {
            self.remove_value(class, name)?;
        }
        for part in [
            "shell\\open\\command",
            "shell\\open",
            "shell",
            "DefaultIcon",
        ] {
            self.prune(&format!("{class}\\{part}"))?;
        }
        self.prune(class)
    }

    fn remove_value(&self, path: &str, name: &str) -> windows_registry::Result<()> {
        if self.read(path, name).is_none() {
            return Ok(());
        }
        let mut options = CURRENT_USER.options();
        let key = options.read().write().open(self.key(path))?;
        key.remove_value(name)
    }

    /// Removes a key that holds nothing.
    fn prune(&self, path: &str) -> windows_registry::Result<()> {
        let path = self.key(path);
        let Ok(key) = CURRENT_USER.open(&path) else {
            return Ok(());
        };
        let is_empty = key.keys()?.next().is_none() && key.values()?.next().is_none();
        drop(key);
        if is_empty {
            CURRENT_USER.remove_tree(&path)
        } else {
            Ok(())
        }
    }
}

fn value_of(root: &Key, path: &str, name: &str) -> Option<String> {
    let value = root.open(path).ok()?.get_string(name).ok()?;
    Some(value).filter(|value| !value.is_empty())
}

fn failed(why: &dyn std::fmt::Display) -> Message {
    Message::new(
        format!("Windows did not take the entry for .frato files: {why}"),
        format!("Windows hat den Eintrag für .frato-Dateien nicht angenommen: {why}"),
    )
}

fn about_others() -> Message {
    Message::new(
        "The installer or another program sees to .frato files; that stays as it is. Windows changes it under \
         “Open with”.",
        "Um .frato-Dateien kümmert sich schon die Installation oder ein anderes Programm; das bleibt so. In Windows \
         lässt es sich unter „Öffnen mit“ ändern.",
    )
}

/// What the command answers in a run that is only a trial.
pub fn about_trials() -> Message {
    Message::new(
        "This run is a trial and enters nothing in Windows.",
        "Dieser Lauf ist nur ein Versuch und trägt in Windows nichts ein.",
    )
}

/// Asked once while nobody opens these files.
pub fn question() -> Message {
    Message::new(
        "Windows does not know .frato files yet. Shall a double click on one open this program? The settings can \
         undo it.",
        "Windows kennt .frato-Dateien noch nicht. Soll ein Doppelklick darauf dieses Programm öffnen? In den \
         Einstellungen lässt es sich zurücknehmen.",
    )
}

pub const YES: Text = Text::new("Yes, enter it", "Ja, eintragen");

/// The values of the command that enters it.
pub fn entering() -> Value {
    json!({OPEN: ON})
}

/// Whether the command is to enter it or to take it back.
pub fn enters(params: &Value) -> bool {
    params.get(OPEN).and_then(Value::as_str) != Some(OFF)
}

fn entered() -> Message {
    Message::new(
        "A double click on a .frato file opens this program from now on.",
        "Ein Doppelklick auf eine .frato-Datei öffnet ab jetzt dieses Programm.",
    )
}

fn taken_back() -> Message {
    Message::new(
        "The entry for .frato files is gone again.",
        "Der Eintrag für .frato-Dateien ist wieder weg.",
    )
}

fn taken_back_beside_others() -> Message {
    Message::new(
        "What this program had entered for .frato files is gone. The installer or another program opens them; that \
         stays as it is.",
        "Was dieses Programm für .frato-Dateien eingetragen hatte, ist weg. Die Installation oder ein anderes Programm \
         öffnet sie; das bleibt so.",
    )
}

fn nothing_there() -> Message {
    Message::new(
        "This program has no entry for .frato files in Windows.",
        "Dieses Programm hat in Windows keinen Eintrag für .frato-Dateien.",
    )
}

/// The row of the settings.
pub fn row(state: &State) -> SettingRow {
    let note = match state {
        State::Nobody | State::Here => Message::new("", ""),
        State::Elsewhere(command) => Message::new(
            format!("Now another folder: {command}"),
            format!("Jetzt ein anderer Ordner: {command}"),
        ),
        State::Others => about_others(),
    };
    let control = if *state == State::Others {
        SettingControl::Fact
    } else {
        SettingControl::Switch {
            off: json!(OFF),
            on: json!(ON),
        }
    };
    let row = SettingRow::new(
        COMMAND.id,
        SettingGroup::Files,
        Text::new("Double click on .frato", "Doppelklick auf .frato"),
        Text::new(
            "Opens the drawing with this program.",
            "Öffnet die Zeichnung mit diesem Programm.",
        ),
        control,
    );
    let is_here = *state == State::Here;
    // It is a matter between the user and Windows, so there is no usual value.
    row.words(Text::new("windows explorer", "Windows Explorer Dateityp"))
        .note(note)
        .holds(if is_here { ON } else { OFF })
        .by(COMMAND.id, OPEN)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key of its own instead of the real classes, gone in the end.
    struct Trial(String);

    impl Trial {
        fn new(name: &str) -> Self {
            Self(format!(
                "Software\\FratoCAD-Test-{name}-{}",
                std::process::id()
            ))
        }

        fn program(&self, path: &str) -> FileType {
            FileType::for_checks(&self.0, Path::new(path)).unwrap()
        }

        fn set(&self, path: &str, name: &str, value: &str) {
            let key = CURRENT_USER.create(format!("{}\\{path}", self.0)).unwrap();
            key.set_string(name, value).unwrap();
        }

        /// Everything below the key as `path|name=value`.
        fn entries(&self) -> Vec<String> {
            fn walk(key: &Key, path: &str, found: &mut Vec<String>) {
                let values = key.values().unwrap();
                found.extend(values.map(|(name, value)| {
                    format!("{path}|{name}={}", String::try_from(value).unwrap())
                }));
                for name in key.keys().unwrap() {
                    found.push(format!("{path}\\{name}"));
                    walk(&key.open(&name).unwrap(), &format!("{path}\\{name}"), found);
                }
            }
            let mut found = Vec::new();
            if let Ok(key) = CURRENT_USER.open(&self.0) {
                walk(&key, "", &mut found);
            }
            found.sort();
            found
        }
    }

    impl Drop for Trial {
        fn drop(&mut self) {
            let _ = CURRENT_USER.remove_tree(&self.0);
        }
    }

    const HERE: &str = "C:\\Eigene Programme\\fratocad.exe";
    const COMMAND_HERE: &str = "\"C:\\Eigene Programme\\fratocad.exe\" \"%1\"";

    #[test]
    fn a_double_click_is_entered_moved_and_taken_back() {
        let trial = Trial::new("own");
        // Another program offers itself for the same files, and that stays.
        trial.set(".frato\\OpenWithProgids", "Viewer.Document", "");
        trial.set("Applications\\viewer.exe", "FriendlyAppName", "Viewer");
        let before = trial.entries();
        let program = trial.program(HERE);
        assert_eq!(program.state(), State::Nobody);
        program.register(Language::German).unwrap();
        assert_eq!(program.state(), State::Here);
        let entries = trial.entries();
        // What the installer writes, too: `msi_package.rs`.
        for entry in [
            "\\.frato|=FratoCAD.Document".to_owned(),
            "\\FratoCAD.Document|=FratoCAD-Modell".to_owned(),
            format!("\\FratoCAD.Document\\DefaultIcon|=\"{HERE}\",-2"),
            "\\FratoCAD.Document\\shell\\open|=Mit FratoCAD öffnen".to_owned(),
            format!("\\FratoCAD.Document\\shell\\open\\command|={COMMAND_HERE}"),
            "\\Applications\\fratocad.exe|FriendlyAppName=FratoCAD".to_owned(),
            format!("\\Applications\\fratocad.exe\\shell\\open\\command|={COMMAND_HERE}"),
        ] {
            assert!(entries.contains(&entry), "{entry} is not in {entries:#?}");
        }

        // The program now lies in another folder and has another name.
        let moved = trial.program("D:\\neu\\frato.exe");
        assert_eq!(moved.state(), State::Elsewhere(COMMAND_HERE.to_owned()));
        moved.register(Language::English).unwrap();
        assert_eq!(moved.state(), State::Here);
        assert!(!trial.entries().iter().any(|entry| entry.contains("Eigene")));
        moved.unregister().unwrap();
        assert_eq!(trial.entries(), before);
        assert_eq!(moved.unregister(), Ok(nothing_there()));
    }

    #[test]
    fn entries_of_others_stay_as_they_are() {
        let installed = "\"C:\\Programs\\FratoCAD\\fratocad.exe\" \"%1\"";
        let refuses = |trial: &Trial, what: &str| {
            let before = trial.entries();
            let program = trial.program(HERE);
            assert_eq!(program.state(), State::Others, "{what}");
            assert!(program.register(Language::German).is_err(), "{what}");
            assert!(program.unregister().is_err(), "{what}");
            assert_eq!(trial.entries(), before, "{what}");
        };
        let command = "FratoCAD.Document\\shell\\open\\command";
        // What others write before us or after us, and whether Windows opens the files with it then.
        for (what, others, is_theirs) in [
            (
                "another program",
                &[(".frato", "", "Viewer.Document")][..],
                true,
            ),
            (
                "the installer",
                &[(".frato", "", DOCUMENT), (command, "", installed)],
                true,
            ),
            (
                "an answer under \"Open with\"",
                &[("UserChoice", "ProgId", "Viewer.Document")],
                true,
            ),
            // Windows makes this one itself.
            (
                "the program under \"Open with\"",
                &[(
                    "Applications\\fratocad.exe\\shell\\open\\command",
                    "",
                    COMMAND_HERE,
                )],
                false,
            ),
        ] {
            let trial = Trial::new("others");
            let write = || {
                for (path, name, value) in others {
                    trial.set(path, name, value);
                }
            };
            write();
            let alone = trial.entries();
            let program = trial.program(HERE);
            if is_theirs {
                refuses(&trial, what);
                CURRENT_USER.remove_tree(&trial.0).unwrap();
                program.register(Language::German).unwrap();
                write();
                assert_eq!(program.state(), State::Others, "{what}");
            } else {
                program.register(Language::German).unwrap();
            }
            program.unregister().unwrap();
            let left = trial.entries();
            if what == "the installer" {
                assert!(
                    left.iter()
                        .all(|entry| !entry.contains("Eigene") || entry.contains("DefaultIcon")),
                    "{left:#?}"
                );
                refuses(&trial, what);
            } else {
                assert_eq!(left, alone, "{what}");
            }
        }

        // The other program is gone again, and with it who opens the files.
        let trial = Trial::new("gone");
        let program = trial.program(HERE);
        program.register(Language::German).unwrap();
        trial.set(".frato", "", "Viewer.Document");
        CURRENT_USER
            .remove_tree(format!("{}\\.frato", trial.0))
            .unwrap();
        assert_eq!(program.state(), State::Nobody);
        program.unregister().unwrap();
        assert_eq!(trial.entries(), Vec::<String>::new());
    }
}
