use frato_timber::ElementId;

/// Why an export failed. Bad input is reported, never a crash.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum BtlxError {
    #[error("element {0} is not in the model")]
    UnknownElement(ElementId),
    #[error("element {0} appears more than once")]
    Duplicate(ElementId),
    #[error("element {id}: {what} is not a valid value")]
    BadValue { id: ElementId, what: &'static str },
    #[error("too many parts: the limit is {0}")]
    Limit(usize),
}

pub type Result<T> = std::result::Result<T, BtlxError>;

impl BtlxError {
    /// The same in German.
    pub fn german(&self) -> String {
        match self {
            Self::UnknownElement(id) => format!("Das Holz {id} gibt es nicht."),
            Self::Duplicate(id) => format!("Das Holz {id} ist doppelt genannt."),
            Self::BadValue { id, .. } => format!("Holz {id}: Ein Maß ist ungültig."),
            Self::Limit(most) => format!("Zu viele Hölzer: erlaubt sind {most}."),
        }
    }
}
