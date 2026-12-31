//! Why a window cannot be built in, in English (`Display`) and German (`german`).

pub type Result<T> = std::result::Result<T, WindowError>;

/// Nothing is built then.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum WindowError {
    #[error("a number is infinite or not a number")]
    NotFinite,
    #[error("{what} can be {}", range(.what, .least, .most, "to"))]
    Measure {
        what: Measure,
        least: f64,
        most: f64,
    },
    #[error("the wall around the window cannot be used")]
    Host,
    #[error("the sills need a gap of at least {needed:.0} mm below the frame")]
    GapBelow { needed: f64 },
    #[error(
        "there the frame would not lie in the wall: its setback from the outer face of the studs can be {least:.0} to {most:.0} mm, negative in front of them"
    )]
    Place { least: f64, most: f64 },
    #[error(
        "the opening is too small for the frame: it has to be at least {width:.0} by {height:.0} mm"
    )]
    SmallOpening { width: f64, height: f64 },
    /// The largest frame is as wide as it is high.
    #[error(
        "the opening is too large: it can be {width:.0} by {height:.0} mm at most, because the frame can be {frame:.0} by {frame:.0} mm, with one casement as with two"
    )]
    LargeOpening { width: f64, height: f64, frame: f64 },
    #[error(
        "the opening is too large for this frame: it can be {width:.0} by {height:.0} mm at most, with gaps of {gap:.0} mm"
    )]
    LooseFrame { width: f64, height: f64, gap: f64 },
    #[error("the shutter box does not fit into the wall: it can be {most:.0} mm deep")]
    DeepBox { most: f64 },
    #[error("the wall has no room for a shutter box there")]
    NoRoomForBox,
    #[error(
        "the glazing bars do not fit: the pane is {width:.0} by {height:.0} mm, and at least {least:.0} mm of glass have to be left between them and beside them"
    )]
    TightBars { width: f64, height: f64, least: f64 },
    #[error("the window cannot be worked out with these values")]
    Unsolved,
}

/// A measure that was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Measure {
    #[error("a side of the frame")]
    Frame,
    #[error("the width of a frame with a sliding leaf")]
    SlidingFrame,
    #[error("the frame below as a threshold")]
    Threshold,
    #[error("the width of a glazing bar")]
    BarWidth,
    #[error("the number of panes in one direction")]
    Panes,
    #[error("a side of the opening")]
    Opening,
    #[error("the thickness of the frame")]
    Depth,
    #[error("the number of casements")]
    Leaves,
    #[error("a gap")]
    Gap,
    #[error("a cover")]
    Cover,
    #[error("the thickness of a board or a sill")]
    Board,
    #[error("the slope of the sill")]
    Slope,
    #[error("the overhang or an end of a sill")]
    Overhang,
    #[error("what lies of the sill under the frame")]
    Tuck,
    #[error("a measure of the support")]
    Support,
    #[error("the width of the surround")]
    Surround,
    #[error("the size of the shutter box")]
    Shutter,
}

impl Measure {
    fn german(self) -> &'static str {
        match self {
            Self::Frame => "Eine Seite des Rahmens",
            Self::SlidingFrame => "Die Breite eines Rahmens mit Schiebeflügel",
            Self::Threshold => "Die Höhe der Schwelle",
            Self::BarWidth => "Die Breite einer Sprosse",
            Self::Panes => "Die Zahl der Scheiben in einer Richtung",
            Self::Opening => "Eine Seite der Öffnung",
            Self::Depth => "Die Rahmendicke",
            Self::Leaves => "Die Zahl der Flügel",
            Self::Gap => "Eine Fuge",
            Self::Cover => "Eine Überdeckung",
            Self::Board => "Die Dicke eines Brettes oder einer Fensterbank",
            Self::Slope => "Die Neigung der Fensterbank",
            Self::Overhang => "Der Überstand oder ein Ende einer Fensterbank",
            Self::Tuck => "Das Stück der Fensterbank unter dem Rahmen",
            Self::Support => "Ein Maß des Auflagers",
            Self::Surround => "Die Breite des Montagerahmens",
            Self::Shutter => "Die Größe des Rollladenkastens",
        }
    }
}

/// The limits of a measure with their unit.
fn range(what: &Measure, least: &f64, most: &f64, to: &str) -> String {
    match what {
        Measure::Leaves | Measure::Panes => format!("{least:.0} {to} {most:.0}"),
        Measure::Slope => format!("{:.0} {to} {:.0}°", least.to_degrees(), most.to_degrees()),
        _ => format!("{least:.0} {to} {most:.0} mm"),
    }
}

impl WindowError {
    /// The same message in German, in a carpenter's words.
    pub fn german(&self) -> String {
        match self {
            Self::NotFinite => "Eine Zahl ist unendlich oder keine Zahl.".to_owned(),
            Self::Measure { what, least, most } => format!(
                "{} kann {} sein.",
                what.german(),
                range(what, least, most, "bis")
            ),
            Self::Host => "Mit dieser Wand um das Fenster lässt sich nicht rechnen.".to_owned(),
            Self::GapBelow { needed } => format!(
                "Die Fensterbänke brauchen unter dem Rahmen mindestens {needed:.0} mm Fuge."
            ),
            Self::Place { least, most } => format!(
                "Dort läge der Rahmen nicht in der Wand: Sein Rücksprung von der Außenseite der Ständer kann {least:.0} bis {most:.0} mm sein, negativ davor."
            ),
            Self::SmallOpening { width, height } => format!(
                "Die Öffnung ist zu klein für den Rahmen: Sie muss mindestens {width:.0} × {height:.0} mm groß sein."
            ),
            Self::LargeOpening {
                width,
                height,
                frame,
            } => format!(
                "Die Öffnung ist zu groß: Sie kann höchstens {width:.0} × {height:.0} mm groß sein, denn der Rahmen geht bis {frame:.0} × {frame:.0} mm, mit einem wie mit zwei Flügeln."
            ),
            Self::LooseFrame { width, height, gap } => format!(
                "Die Öffnung ist zu groß für diesen Rahmen: Sie kann höchstens {width:.0} × {height:.0} mm groß sein, mit {gap:.0} mm Fuge."
            ),
            Self::NoRoomForBox => {
                "Für einen Rollladenkasten ist dort in der Wand kein Platz.".to_owned()
            }
            Self::DeepBox { most } => format!(
                "Der Rollladenkasten passt nicht in die Wand: Er kann {most:.0} mm tief sein."
            ),
            Self::TightBars {
                width,
                height,
                least,
            } => format!(
                "Die Sprossen passen nicht: Die Scheibe ist {width:.0} × {height:.0} mm groß, und zwischen und neben ihnen müssen mindestens {least:.0} mm Glas bleiben."
            ),
            Self::Unsolved => {
                "Mit diesen Werten lässt sich das Fenster nicht berechnen.".to_owned()
            }
        }
    }
}
