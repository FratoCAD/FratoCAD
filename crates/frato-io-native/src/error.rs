use std::fmt;
use std::io;

use frato_command::Message;

/// What went wrong, for callers that react differently to different failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// Reading or writing the file system failed.
    Io,
    /// The target is open in another program and cannot be replaced.
    FileLocked,
    /// The target is marked as one that must not be written.
    ReadOnly,
    /// Not a FratoCAD file, or damaged (bad archive, missing or invalid `model.json`).
    Invalid,
    /// An entry name is not allowed (`..`, absolute path, drive letter, backslash, duplicate).
    InvalidName,
    /// A configured limit was exceeded.
    LimitExceeded,
    /// The file was written by a newer version of the format.
    NewerVersion { found: u32, supported: u32 },
    /// An upgrade step failed.
    Upgrade,
    /// The document could not be turned into JSON.
    Serialize,
}

/// An error with a message in English and German.
#[derive(Debug, Clone)]
pub struct Error {
    kind: ErrorKind,
    message: Message,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Why the system did not do it, in words instead of its number.
pub fn reason(source: &io::Error) -> Message {
    use io::ErrorKind::*;
    // Windows: another program has the file open, or a part of it.
    if cfg!(windows) && matches!(source.raw_os_error(), Some(32 | 33)) {
        return Message::new(
            "another program has it open.",
            "Ein anderes Programm hat sie geöffnet.",
        );
    }
    match source.kind() {
        NotFound => Message::new("it is not there.", "Es gibt sie nicht."),
        PermissionDenied => Message::new("that is not allowed.", "Das ist nicht erlaubt."),
        AlreadyExists => Message::new("it is there already.", "Es gibt sie schon."),
        StorageFull | QuotaExceeded => {
            Message::new("the disk is full.", "Der Datenträger ist voll.")
        }
        ReadOnlyFilesystem => Message::new(
            "nothing can be written on this disk.",
            "Auf diesen Datenträger lässt sich nichts schreiben.",
        ),
        InvalidFilename | InvalidInput => {
            Message::new("its name cannot be used.", "Ihr Name ist nicht brauchbar.")
        }
        IsADirectory => Message::new("it is a folder.", "Das ist ein Ordner."),
        NotADirectory => Message::new(
            "a part of the path is no folder.",
            "Ein Teil des Pfades ist kein Ordner.",
        ),
        UnexpectedEof => Message::new("it ends too early.", "Sie hört zu früh auf."),
        TimedOut | HostUnreachable | NetworkUnreachable | NetworkDown | ConnectionReset
        | ConnectionAborted | NotConnected => Message::new(
            "the network does not answer.",
            "Das Netzwerk antwortet nicht.",
        ),
        _ => match source.raw_os_error() {
            Some(code) => Message::new(
                format!("the system reports error {code}."),
                format!("Das System meldet Fehler {code}."),
            ),
            None => Message::new("the reason is not known.", "Der Grund ist nicht bekannt."),
        },
    }
}

impl Error {
    pub fn new(kind: ErrorKind, message: Message) -> Self {
        Self { kind, message }
    }

    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    pub fn message(&self) -> &Message {
        &self.message
    }

    pub(crate) fn invalid(en: impl Into<String>, de: impl Into<String>) -> Self {
        Self::new(ErrorKind::Invalid, Message::new(en, de))
    }

    pub(crate) fn limit(en: impl Into<String>, de: impl Into<String>) -> Self {
        Self::new(ErrorKind::LimitExceeded, Message::new(en, de))
    }

    /// A limit of reading that is met when writing: says that nothing was written, and why.
    pub(crate) fn not_saved(self) -> Self {
        if self.kind != ErrorKind::LimitExceeded {
            return self;
        }
        let Message { en, de, .. } = self.message;
        Self::limit(
            format!("Not saved, because the file could not be opened again. {en}"),
            format!("Nicht gespeichert, weil sich die Datei nicht wieder öffnen ließe. {de}"),
        )
    }

    pub(crate) fn name(name: &str, reason_en: &str, reason_de: &str) -> Self {
        let shown = shorten(name);
        Self::new(
            ErrorKind::InvalidName,
            Message::new(
                format!("Entry name '{shown}' is not allowed: {reason_en}"),
                format!("Der Eintragsname „{shown}“ ist nicht erlaubt: {reason_de}"),
            ),
        )
    }

    pub(crate) fn io(action_en: &str, action_de: &str, path: &str, source: &io::Error) -> Self {
        let why = reason(source);
        Self::new(
            ErrorKind::Io,
            Message::new(
                format!("Could not {action_en} '{path}': {}", why.en),
                format!("„{path}“ konnte nicht {action_de} werden: {}", why.de),
            ),
        )
    }

    /// A file that cannot be opened or read, for the readers of other formats.
    pub fn reading(path: &std::path::Path, source: &io::Error) -> Self {
        Self::io("read", "gelesen", &path.display().to_string(), source)
    }

    pub(crate) fn locked(path: &str) -> Self {
        Self::new(
            ErrorKind::FileLocked,
            Message::new(
                format!(
                    "Cannot replace '{path}': the file is open in another program. Close it and save again."
                ),
                format!(
                    "„{path}“ kann nicht ersetzt werden: Die Datei ist in einem anderen Programm geöffnet. Dort schließen und noch einmal speichern."
                ),
            ),
        )
    }

    pub(crate) fn read_only(path: &str) -> Self {
        Self::new(
            ErrorKind::ReadOnly,
            Message::new(
                format!(
                    "'{path}' is write-protected and was not changed. Save under another name, or take the protection away in the properties of the file."
                ),
                format!(
                    "„{path}“ ist schreibgeschützt und blieb unverändert. Unter einem anderen Namen speichern oder den Schreibschutz in den Eigenschaften der Datei aufheben."
                ),
            ),
        )
    }

    pub(crate) fn no_entry(folder: &str) -> Self {
        Self::new(
            ErrorKind::ReadOnly,
            Message::new(
                format!(
                    "Nothing may be written into the folder '{folder}'. Save in another place."
                ),
                format!(
                    "In den Ordner „{folder}“ darf nicht geschrieben werden. An einem anderen Ort speichern."
                ),
            ),
        )
    }

    /// What exactly is wrong inside helps nobody who draws, so it is not told.
    pub(crate) fn damaged() -> Self {
        Self::invalid(
            "The file is damaged or no file of FratoCAD, and cannot be opened.",
            "Die Datei ist beschädigt oder keine Datei von FratoCAD und lässt sich nicht öffnen.",
        )
    }

    /// Says too where the version before this one lies.
    pub(crate) fn with_previous(self, previous: &str) -> Self {
        let Message { en, de, .. } = self.message;
        let message = Message::new(
            format!(
                "{en} The version before it is still there: '{previous}'. Rename it so that it ends in .frato and open it."
            ),
            format!(
                "{de} Die Fassung davor gibt es noch: „{previous}“. So umbenennen, dass sie auf .frato endet, und öffnen."
            ),
        );
        Self { message, ..self }
    }

    pub(crate) fn newer(found: u32, supported: u32) -> Self {
        Self::new(
            ErrorKind::NewerVersion { found, supported },
            Message::new(
                format!(
                    "This file uses format version {found}, but this program reads up to version {supported}. Please update FratoCAD."
                ),
                format!(
                    "Diese Datei hat Formatversion {found}, dieses Programm liest bis Version {supported}. FratoCAD muss aktualisiert werden."
                ),
            ),
        )
    }
}

/// At most 80 characters of a hostile string, without control characters.
fn shorten(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .take(80)
        .collect()
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message.en)
    }
}

impl std::error::Error for Error {}
