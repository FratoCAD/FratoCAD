/// Why a geometric description was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GeomError {
    #[error("{0} must be a finite number")]
    NotFinite(&'static str),
    #[error("{0} must be greater than zero")]
    NotPositive(&'static str),
    #[error("the directions are zero or parallel")]
    DegenerateFrame,
    #[error("a profile needs at least three different corners and an area")]
    DegenerateProfile,
    #[error("the profile crosses or touches itself")]
    SelfIntersecting,
    #[error("the outline has too many corners to be checked")]
    TooIntricate,
    #[error("a hole must lie inside the outline and apart from other holes")]
    MisplacedHole,
    #[error("the body cannot be used: {0}")]
    BadBody(&'static str),
}

pub type Result<T> = std::result::Result<T, GeomError>;

/// Returns `value` unless it is infinite or not a number.
pub fn finite(value: f64, name: &'static str) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(GeomError::NotFinite(name))
    }
}

/// Returns `value` if it is finite and greater than zero.
pub fn positive(value: f64, name: &'static str) -> Result<f64> {
    if finite(value, name)? > 0.0 {
        Ok(value)
    } else {
        Err(GeomError::NotPositive(name))
    }
}

impl GeomError {
    /// The same in German, in plain words of the trade.
    pub fn german(&self) -> &'static str {
        match self {
            Self::NotFinite(_) => "Eine Zahl ist unendlich oder keine Zahl.",
            Self::NotPositive(_) => "Ein Maß muss größer als null sein.",
            Self::DegenerateFrame => "Die Richtungen sind null oder parallel.",
            Self::DegenerateProfile => "Der Umriss braucht mindestens drei Ecken und eine Fläche.",
            Self::SelfIntersecting => "Der Umriss kreuzt oder berührt sich selbst.",
            Self::TooIntricate => "Der Umriss hat zu viele Ecken, um ihn zu prüfen.",
            Self::MisplacedHole => {
                "Eine Aussparung muss im Umriss liegen und Abstand zu anderen halten."
            }
            Self::BadBody(_) => "Der Körper ist beschädigt.",
        }
    }
}
