use frato_command::Message;

/// Why a stream could not be read at all. Damage to single bodies is no error, see
/// [`AcisBody::notes`](crate::AcisBody::notes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AcisError {
    #[error("this is not a binary ACIS stream")]
    NotAcis,
    #[error("this kind of ACIS stream is not supported, only the binary form with 32-bit numbers")]
    Unsupported,
    #[error("the beginning of the ACIS stream is damaged")]
    Header,
    #[error("the ACIS stream is larger than {} MB", crate::MOST_BYTES >> 20)]
    TooLarge,
    #[error("the ACIS stream has more than {} bodies", crate::MOST_BODIES)]
    TooManyBodies,
}

pub type Result<T> = std::result::Result<T, AcisError>;

impl AcisError {
    /// The error in every language of the application.
    pub fn message(&self) -> Message {
        let german = match self {
            Self::NotAcis => "Das sind keine binären ACIS-Daten.".to_owned(),
            Self::Unsupported => "Diese Art von ACIS-Daten wird nicht unterstützt, nur die \
                binäre Form mit 32-Bit-Zahlen."
                .to_owned(),
            Self::Header => "Der Anfang der ACIS-Daten ist beschädigt.".to_owned(),
            Self::TooLarge => format!(
                "Die ACIS-Daten sind größer als {} MB.",
                crate::MOST_BYTES >> 20
            ),
            Self::TooManyBodies => format!(
                "Die ACIS-Daten enthalten mehr als {} Körper.",
                crate::MOST_BODIES
            ),
        };
        Message::new(self.to_string(), german)
    }
}
