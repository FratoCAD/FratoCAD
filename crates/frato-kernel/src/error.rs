use frato_geom::GeomError;

/// Why a solid could not be built, measured or exchanged.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum KernelError {
    #[error(transparent)]
    Geometry(#[from] GeomError),
    #[error("the {0} is outside the range of 0.001 mm to 10 km")]
    OutOfRange(&'static str),
    /// `index` counts the given cuts from zero.
    #[error("cut number {} leaves nothing of the part", .index + 1)]
    NothingLeft { index: usize },
    /// `index` counts the given cuts from zero.
    #[error("cut number {} failed: {cause}", .index + 1)]
    Cut {
        index: usize,
        cause: Box<KernelError>,
    },
    #[error("the solid is not valid: {0}")]
    Invalid(String),
    #[error("the solid cannot be meshed: {0}")]
    Mesh(String),
    /// A STEP file that cannot be read or written.
    #[error("{0}")]
    Step(String),
    #[error("the length or angle unit #{0} has no usable conversion factor")]
    StepUnit(u64),
    #[error("{operation} failed: {reason}")]
    Failed {
        operation: &'static str,
        reason: String,
    },
    #[error("the geometry kernel stopped unexpectedly: {0}")]
    Internal(String),
}

pub type Result<T> = std::result::Result<T, KernelError>;

/// Turns a SolidCore error into ours, naming what was being done.
pub(crate) fn failed(operation: &'static str) -> impl Fn(solidcore_ops::Error) -> KernelError {
    move |error| match error {
        solidcore_ops::Error::Internal(reason) => KernelError::Internal(reason),
        other => KernelError::Failed {
            operation,
            reason: other.to_string(),
        },
    }
}

impl KernelError {
    /// The same in German. Details that only the kernel's own English text has are left out.
    pub fn german(&self) -> String {
        match self {
            Self::Geometry(error) => error.german().to_owned(),
            Self::OutOfRange(_) => "Ein Maß liegt außerhalb von 0,001 mm bis 10 km.".to_owned(),
            Self::NothingLeft { index } => format!(
                "Schnitt Nummer {} nimmt vom Holz alles weg.",
                index.saturating_add(1)
            ),
            Self::Cut { index, cause } => format!(
                "Schnitt Nummer {} ist fehlgeschlagen: {}",
                index.saturating_add(1),
                cause.german()
            ),
            Self::Invalid(_) => "Der Körper ist nicht gültig.".to_owned(),
            Self::Mesh(_) => "Der Körper lässt sich nicht in ein Netz zerlegen.".to_owned(),
            Self::Step(_) => "Die STEP-Datei lässt sich nicht lesen oder schreiben.".to_owned(),
            Self::StepUnit(id) => {
                format!(
                    "Die Längen- oder Winkeleinheit #{id} hat keinen brauchbaren Umrechnungsfaktor."
                )
            }
            Self::Failed { operation, .. } => format!(
                "Der Geometriekern konnte nicht {}.",
                operation_de(operation)
            ),
            Self::Internal(_) => "Der Geometriekern ist unerwartet stehen geblieben.".to_owned(),
        }
    }
}

fn operation_de(operation: &str) -> &'static str {
    match operation {
        "uniting the shapes to remove" => "die zu entfernenden Formen vereinigen",
        "copying the solid" => "den Körper kopieren",
        "joining two solids" => "zwei Körper vereinigen",
        "removing material" => "Material abtragen",
        "reading the solid" => "den Körper lesen",
        "building the shape" => "die Form bauen",
        "moving the solid" => "den Körper verschieben",
        "measuring the extent" => "die Ausdehnung messen",
        "measuring the volume" => "den Rauminhalt messen",
        "measuring the area" => "die Oberfläche messen",
        "finding the common part" => "den gemeinsamen Teil finden",
        "counting the faces" => "die Flächen zählen",
        "reading the faces" => "die Flächen lesen",
        "checking the solid" => "den Körper prüfen",
        "placing the imported solid" => "den eingelesenen Körper platzieren",
        "building the imported solid" => "den eingelesenen Körper bauen",
        _ => "rechnen",
    }
}
