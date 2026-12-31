use crate::Note;

/// Why a file could not be read. A broken single element is not an error: it is left out and
/// counted in [`Drawing::notes`](crate::Drawing::notes).
#[derive(Debug, thiserror::Error)]
pub enum DxfError {
    #[error("reading the file failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("the file is not a DXF file")]
    NotDxf,
    #[error("the file is a DWG drawing; save it as DXF first")]
    Dwg,
    #[error("damaged DXF file at byte {offset}: {what}")]
    Syntax { offset: usize, what: &'static str },
    #[error("the file exceeds a limit: {0}")]
    Limit(&'static str),
}

pub type Result<T> = std::result::Result<T, DxfError>;

impl DxfError {
    /// The message for the user, in both languages.
    pub fn localized(&self) -> Note {
        match self {
            DxfError::Io(e) => Note::new(
                format!("The file could not be read: {e}"),
                format!("Die Datei konnte nicht gelesen werden: {e}"),
            ),
            DxfError::NotDxf => Note::new("This is not a DXF file.", "Das ist keine DXF-Datei."),
            DxfError::Dwg => Note::new(
                "This is a DWG drawing. Save it as DXF in the program that made it, or convert it with a free DWG converter.",
                "Das ist eine DWG-Zeichnung. Im Programm, das sie erstellt hat, als DXF speichern, oder mit einem kostenlosen DWG-Konverter umwandeln.",
            ),
            DxfError::Syntax { offset, .. } => Note::new(
                format!("The DXF file is damaged (near byte {offset})."),
                format!("Die DXF-Datei ist beschädigt (nahe Byte {offset})."),
            ),
            DxfError::Limit(what) => Note::new(
                format!("The file is too large or too complex: {what}."),
                format!(
                    "Die Datei ist zu groß oder zu verwickelt: {}.",
                    limit_de(what)
                ),
            ),
        }
    }
}

fn limit_de(what: &str) -> &str {
    match what {
        "file size" => "Dateigröße",
        "number of value pairs" => "Anzahl der Werte",
        "number of elements" => "Anzahl der Elemente",
        "number of vertices" => "Anzahl der Punkte",
        "number of layers" => "Anzahl der Ebenen",
        "number of blocks" => "Anzahl der Blöcke",
        "block expansion" => "Blöcke, die zu oft ineinander eingefügt sind",
        _ => "Grenze überschritten",
    }
}
