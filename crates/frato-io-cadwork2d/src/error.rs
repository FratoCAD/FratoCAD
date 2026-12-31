use frato_io_dxf::Note;

/// Why a file could not be read. A single broken element is not an error: it is left out and
/// counted in the notes of the drawing.
#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    #[error("reading the file failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("not a cadwork 2D file")]
    NotAPlan,
    #[error("a zip archive without a 2D plan")]
    Archive,
    /// Made unreadable on purpose, as cadwork does with 3D files; no plan like this was seen yet.
    #[error("the drawing is scrambled")]
    Locked,
    #[error("the file has no drawing sections")]
    NoDrawing,
    #[error("the drawing sections of file version {0} have an unknown layout")]
    UnknownVersion(i32),
    #[error("damaged at byte {offset}: {what}")]
    Damaged { offset: usize, what: &'static str },
    #[error("the file exceeds a limit: {0}")]
    Limit(Limit),
}

/// The bound that a file went over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Limit {
    #[error("file size")]
    Bytes,
    #[error("number of records")]
    Records,
    #[error("number of elements")]
    Elements,
}

pub type Result<T> = std::result::Result<T, PlanError>;

impl PlanError {
    /// The message for the user, in both languages.
    pub fn localized(&self) -> Note {
        match self {
            Self::Io(e) => Note::new(
                format!("The file could not be read: {e}"),
                format!("Die Datei konnte nicht gelesen werden: {e}"),
            ),
            Self::NotAPlan => Note::new(
                "This is not a cadwork 2D file.",
                "Das ist keine cadwork-2D-Datei.",
            ),
            Self::Archive => Note::new(
                "This is a cadwork 3D file or another archive, not a 2D plan.",
                "Das ist eine cadwork-3D-Datei oder ein anderes Archiv, kein 2D-Plan.",
            ),
            Self::Locked => Note::new(
                "The data in this file has been made unreadable, most likely to lock it. In cadwork, \
                 open it and save it without a lock.",
                "Die Daten in dieser Datei sind unlesbar gemacht, vermutlich ist sie gesperrt. \
                 Bitte in cadwork öffnen und ohne Sperre speichern.",
            ),
            Self::NoDrawing => Note::new(
                "The file comes from cadwork but holds no plan. It may be a part of a catalogue.",
                "Die Datei stammt aus cadwork, enthält aber keinen Plan. Vielleicht ist es ein \
                 Katalogteil.",
            ),
            Self::UnknownVersion(version) => Note::new(
                format!(
                    "FratoCAD cannot read this version of cadwork 2D files yet (file version \
                     {version}). Export the plan as DXF."
                ),
                format!(
                    "Diese Version der cadwork-2D-Dateien kann FratoCAD noch nicht lesen \
                     (Dateiversion {version}). Den Plan bitte als DXF ausgeben."
                ),
            ),
            Self::Damaged { offset, .. } => Note::new(
                format!("The cadwork file is damaged (near byte {offset})."),
                format!("Die cadwork-Datei ist beschädigt (nahe Byte {offset})."),
            ),
            Self::Limit(limit) => {
                let what = match limit {
                    Limit::Bytes => "Dateigröße",
                    Limit::Records => "Anzahl der Datensätze",
                    Limit::Elements => "Anzahl der Elemente",
                };
                Note::new(
                    format!("The file is too large to open: {limit}."),
                    format!("Die Datei ist zu groß zum Öffnen: {what}."),
                )
            }
        }
    }
}
