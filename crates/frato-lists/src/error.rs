/// Why a list could not be built. Bad input is reported, never a crash.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ListError {
    #[error("element #{0} appears more than once")]
    DuplicateId(u64),
    #[error("part #{id}: {what} is not a finite, positive value")]
    BadValue { id: u64, what: &'static str },
    #[error("invalid setting: {0}")]
    BadSetting(&'static str),
    #[error("the part numbers are used up")]
    NumberOverflow,
    #[error("the list is too large: {0}")]
    TooLarge(&'static str),
    #[error("the layout cannot be used: {0}")]
    Layout(String),
    #[error("the xlsx file could not be written: {0}")]
    Xlsx(String),
}

pub type Result<T> = std::result::Result<T, ListError>;

impl ListError {
    /// The same in German.
    pub fn german(&self) -> String {
        match self {
            Self::DuplicateId(id) => format!("Das Holz #{id} kommt mehrfach vor."),
            Self::BadValue { id, .. } => {
                format!("Holz #{id}: Ein Maß ist keine endliche, positive Zahl.")
            }
            Self::BadSetting(_) => "Eine Einstellung ist ungültig.".to_owned(),
            Self::NumberOverflow => "Die Nummern der Teile sind aufgebraucht.".to_owned(),
            Self::TooLarge(_) => "Die Liste ist zu groß.".to_owned(),
            Self::Layout(_) => "Das Layout lässt sich nicht verwenden.".to_owned(),
            Self::Xlsx(_) => "Die xlsx-Datei ließ sich nicht schreiben.".to_owned(),
        }
    }
}
