/// Why an export or import failed. Bad input is reported, never a crash.
#[derive(Debug, thiserror::Error)]
pub enum IfcError {
    #[error("reading or writing failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("element #{id}: {what} is not a valid value")]
    BadValue { id: u64, what: &'static str },
    #[error("the group {0} is there twice or does not fit in what it is a part of")]
    BadWhole(String),
    #[error("joint #{joint}: {what} of its hardware is not a valid value")]
    BadHardware { joint: u64, what: &'static str },
    #[error("element #{0} appears more than once")]
    DuplicateId(u64),
    #[error("not a readable STEP file at byte {offset}: {what}")]
    Syntax { offset: usize, what: &'static str },
    #[error("the file is not an IFC file")]
    NotIfc,
    #[error("the file exceeds a limit: {0}")]
    Limit(&'static str),
    #[error("not supported: {0}")]
    Unsupported(&'static str),
}

pub type Result<T> = std::result::Result<T, IfcError>;

impl IfcError {
    /// The same in German.
    pub fn german(&self) -> String {
        match self {
            Self::Io(error) => format!("Lesen oder Schreiben ist fehlgeschlagen: {error}"),
            Self::BadValue { id, .. } => format!("Holz #{id}: Ein Maß ist ungültig."),
            Self::BadWhole(name) => {
                format!("Die Baugruppe {name} gibt es doppelt, oder sie passt nicht in ihr Ganzes.")
            }
            Self::BadHardware { joint, .. } => {
                format!("Verbindung #{joint}: Ein Maß der Verbindungsmittel ist ungültig.")
            }
            Self::DuplicateId(id) => format!("Das Holz #{id} kommt mehrfach vor."),
            Self::Syntax { offset, .. } => {
                format!("Das ist keine lesbare STEP-Datei (Stelle {offset}).")
            }
            Self::NotIfc => "Die Datei ist keine IFC-Datei.".to_owned(),
            Self::Limit(_) => "Die Datei überschreitet eine Grenze.".to_owned(),
            Self::Unsupported(_) => "Das wird nicht unterstützt.".to_owned(),
        }
    }
}
