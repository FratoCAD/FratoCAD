/// Why a sheet could not be made. Bad input is reported, never a crash.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DrawingError {
    #[error("part \"{part}\": {what} is not a valid value")]
    BadValue { part: String, what: &'static str },
    #[error("the plan has no valid {0}")]
    BadPlan(&'static str),
    #[error("the view \"{0}\" shows no part")]
    EmptyView(String),
    #[error("a limit of the drawing is exceeded: {0}")]
    Limit(&'static str),
    #[error("this does not fit on the sheet in any scale")]
    DoesNotFit,
    #[error("the title block leaves no room for the drawing")]
    TitleTooHigh,
    #[error("the title block cannot be drawn: {0}")]
    Title(#[from] crate::title_data::TitleError),
    #[error("the list has too many columns for a page")]
    TooWide,
    #[error("there is no sheet to write")]
    NoSheet,
    #[error("the typeface cannot be used: {0}")]
    Typeface(String),
}

pub type Result<T> = std::result::Result<T, DrawingError>;

impl DrawingError {
    /// The same in German.
    pub fn german(&self) -> String {
        match self {
            Self::BadValue { part, .. } => format!("Teil „{part}“: Ein Wert ist ungültig."),
            Self::BadPlan(_) => "Dem Plan fehlt eine gültige Angabe.".to_owned(),
            Self::EmptyView(view) => format!("Die Ansicht „{view}“ zeigt kein Holz."),
            Self::Limit(_) => "Eine Grenze der Zeichnung ist überschritten.".to_owned(),
            Self::DoesNotFit => "Das passt in keinem Maßstab auf das Blatt.".to_owned(),
            Self::TitleTooHigh => {
                "Das Schriftfeld lässt keinen Platz für die Zeichnung.".to_owned()
            }
            Self::Title(error) => format!(
                "Das Schriftfeld lässt sich nicht zeichnen: {}.",
                error.german()
            ),
            Self::TooWide => "Die Liste hat zu viele Spalten für eine Seite.".to_owned(),
            Self::NoSheet => "Es gibt kein Blatt zum Schreiben.".to_owned(),
            Self::Typeface(_) => "Die Schrift lässt sich nicht verwenden.".to_owned(),
        }
    }
}
