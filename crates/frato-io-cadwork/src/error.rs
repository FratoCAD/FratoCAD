use frato_command::Message;

use crate::firebird::DatabaseError;

/// Why a file could not be opened. The `Display` text is for logs; people see [`Self::message`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CadworkError {
    #[error("not a zip archive")]
    NotAnArchive,
    #[error("the archive has no {0}")]
    MissingEntry(&'static str),
    #[error("{0} cannot be unpacked")]
    BrokenEntry(&'static str),
    /// The beginning of the database is overwritten, along with its name in the archive. Two of 104
    /// catalogues are like this, in the same way, and nothing else in them is damaged.
    #[error("the database is scrambled")]
    Locked,
    #[error("{0} is too large")]
    TooLarge(&'static str),
    #[error("the database: {0}")]
    Database(#[from] DatabaseError),
    #[error("the database has no table {0}")]
    MissingTable(&'static str),
}

pub type Result<T> = std::result::Result<T, CadworkError>;

impl CadworkError {
    pub fn message(&self) -> Message {
        match self {
            Self::NotAnArchive | Self::MissingEntry(_) => Message::new(
                "This is not a cadwork 3D file, or it comes from a very old version. In cadwork, \
                 open it in a current version and save it again.",
                "Das ist keine cadwork-3D-Datei, oder sie stammt aus einer sehr alten Version. \
                 In cadwork mit einer aktuellen Version öffnen und neu speichern.",
            ),
            Self::Locked => Message::new(
                "The data in this file has been made unreadable, most likely to lock it. In cadwork, \
                 open it and save it without a lock.",
                "Die Daten in dieser Datei sind unlesbar gemacht, vermutlich ist sie gesperrt. \
                 In cadwork öffnen und ohne Sperre speichern.",
            ),
            Self::TooLarge(entry) => Message::new(
                format!("The file is too large to open: {entry} exceeds the limit."),
                format!("Die Datei ist zu groß zum Öffnen: {entry} überschreitet die Grenze."),
            ),
            Self::Database(DatabaseError::Limit(_)) => Message::new(
                "The file is too large to open: its database exceeds the limit.",
                "Die Datei ist zu groß zum Öffnen: Die Datenbank überschreitet die Grenze.",
            ),
            Self::Database(DatabaseError::Version(major, minor)) => Message::new(
                format!(
                    "This cadwork version stores its data in a way FratoCAD cannot read yet \
                     (database format {major}.{minor})."
                ),
                format!(
                    "Diese cadwork-Version speichert ihre Daten so, wie FratoCAD sie noch nicht \
                     lesen kann (Datenbankformat {major}.{minor})."
                ),
            ),
            Self::BrokenEntry(_) | Self::Database(_) | Self::MissingTable(_) => Message::new(
                format!("The cadwork file is damaged and cannot be read ({self})."),
                format!("Die cadwork-Datei ist beschädigt und lässt sich nicht lesen ({self})."),
            ),
        }
    }
}
