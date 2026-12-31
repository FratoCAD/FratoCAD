//! Everything a floor can refuse or remark on, in English (`Display`) and German (`german`).

use frato_wall::MAX_JOINTS;

use crate::plan::{
    MAX_EXTENT, MAX_GIRDERS, MAX_LAYERS, MAX_OPENINGS, MAX_PARTS, MAX_SIDES, MAX_WALLS,
};

pub type Result<T> = std::result::Result<T, FloorError>;

/// Why a floor could not be worked out. Nothing is built then.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum FloorError {
    #[error("a number is infinite or not a number")]
    NotFinite,
    #[error("a height or position is too large")]
    TooLarge,
    #[error("the outline needs at least three corners")]
    TooFewCorners,
    #[error("the outline has {0} sides, at most {MAX_SIDES} are possible")]
    TooManySides(usize),
    #[error("the outline has {corners} corners but numbers for {sides} sides")]
    SideCount { corners: usize, sides: usize },
    #[error("side {side} is only {length:.2} mm long")]
    ShortSide { side: u32, length: f64 },
    #[error("the outline crosses or touches itself")]
    Crossing,
    #[error("the floor is longer than {metres:.0} m", metres = MAX_EXTENT / 1000.0)]
    TooLong,
    #[error("the joists need a direction in plan")]
    Direction,
    #[error("{0} cannot be used: too small or too large")]
    Measure(Measure),
    /// A measure outside its limits, in millimetres, with what was given.
    #[error("{measure} is {value} mm, allowed is {low} to {high} mm")]
    Outside {
        measure: Measure,
        value: f64,
        low: f64,
        high: f64,
    },
    #[error("a floor may have at most {MAX_LAYERS} layers on the joists and as many below")]
    TooManyLayers,
    #[error(
        "the layers of a floor can be sheets, battens, insulation, membrane and air, but not studs"
    )]
    LayerKind,
    #[error("a floor may know at most {MAX_WALLS} walls")]
    TooManyWalls,
    #[error(
        "wall {0} cannot be used for the floor: its place or thickness is unusable, or it is there twice"
    )]
    Wall(u32),
    #[error("the outline leaves no room for joists behind a rim as wide as this")]
    Rim,
    #[error("a floor may have at most {MAX_OPENINGS} openings")]
    TooManyOpenings,
    #[error("opening {0} is there twice")]
    DuplicateOpening(u32),
    #[error("opening {0} needs a length and a width of at least 1 mm")]
    OpeningSize(u32),
    #[error("opening {0} must lie square to the joists")]
    OpeningTurned(u32),
    #[error("opening {0}, with the distance kept around it, reaches beyond the edge of the floor")]
    OpeningOutside(u32),
    #[error(
        "between opening {opening} and the edge of the floor there is no room for the timber beside it: leave {needed:.0} mm, or let the opening reach the edge"
    )]
    OpeningNearEdge { opening: u32, needed: f64 },
    #[error(
        "openings {first} and {second} are so close that their timbers are in each other's way"
    )]
    OpeningsTooClose { first: u32, second: u32 },
    #[error("a floor may have at most {MAX_GIRDERS} girders")]
    TooManyGirders,
    #[error("girder {0} is there twice")]
    DuplicateGirder(u32),
    #[error(
        "the measures of girder {0} cannot be used: length, section, or the section, spacing or foot of its posts"
    )]
    GirderSize(u32),
    #[error("girder {0} must lie square to the joists that hang in it")]
    GirderTurned(u32),
    #[error("girder {0} is lower than the joists that hang in it")]
    GirderLow(u32),
    #[error(
        "not enough room for girder {0} under the joists. Move the girder or a wall in its way"
    )]
    GirderNowhere(u32),
    #[error("girder {girder} runs through opening {opening}")]
    GirderInOpening { girder: u32, opening: u32 },
    #[error("girders {first} and {second} are in each other's way")]
    GirdersCross { first: u32, second: u32 },
    #[error("there is no height for posts under girder {0}: their foot lies too high")]
    PostsTooShort(u32),
    #[error(
        "a floor may have at most {MAX_JOINTS} joints between elements, each with a number of its own"
    )]
    Joints,
    #[error("these values would give more than {MAX_PARTS} parts; choose a larger spacing")]
    TooManyParts,
    #[error(
        "the floor cannot be worked out with these values; change a corner or an opening a little"
    )]
    Unsolved,
}

/// A measure of the rules that was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Measure {
    #[error("the section of the timbers")]
    Section,
    #[error("the spacing of the joists")]
    Spacing,
    #[error("the line where the joists begin")]
    GridLine,
    #[error("the least clear distance")]
    MinClear,
    #[error("the shortest joist")]
    Shortest,
    #[error("the size of the sheets")]
    Sheet,
    #[error("the offset of the rows")]
    RowOffset,
    #[error("the narrowest strip")]
    Strip,
    #[error("the thickness of a layer")]
    Layer,
    #[error("the longest joist")]
    Longest,
    #[error("the overlap of two pieces of a joist")]
    Overlap,
    #[error("the distance between rows of blocking")]
    Rows,
    #[error("the width or spacing of the battens")]
    Battens,
    #[error("the size of the elements")]
    Element,
}

/// A number without needless decimals, with a decimal comma.
fn plain(value: f64) -> String {
    if !value.is_finite() {
        return "keine Zahl".to_owned();
    }
    if value.fract() == 0.0 {
        return format!("{value:.0}");
    }
    let text = format!("{value:.2}").replace('.', ",");
    text.trim_end_matches('0').trim_end_matches(',').to_owned()
}

impl Measure {
    fn german(self) -> &'static str {
        match self {
            Self::Section => "Der Querschnitt der Balken",
            Self::Spacing => "Der Balkenabstand",
            Self::GridLine => "Die Linie, an der die Balken beginnen,",
            Self::MinClear => "Der Mindestabstand",
            Self::Shortest => "Die kleinste Balkenlänge",
            Self::Sheet => "Das Plattenmaß",
            Self::RowOffset => "Der Versatz der Reihen",
            Self::Strip => "Der schmalste Streifen",
            Self::Layer => "Die Dicke einer Schicht",
            Self::Longest => "Die größte Balkenlänge",
            Self::Overlap => "Die Überlappung zweier Balkenstücke",
            Self::Rows => "Der Abstand der Füllholzreihen",
            Self::Battens => "Breite oder Abstand der Latten",
            Self::Element => "Die Größe der Elemente",
        }
    }
}

impl Measure {
    /// What may be given, in millimetres (see the checks of the plan).
    fn allowed(self) -> &'static str {
        match self {
            Self::Section => "10 bis 1000 mm je Seite",
            Self::Spacing => {
                "von der Balkenbreite plus 10 mm (bei gleichmäßigem Abstand das Doppelte davon) bis 5000 mm"
            }
            Self::GridLine => "höchstens 10000000 mm von null",
            Self::MinClear | Self::Strip => "0 bis 1000 mm",
            Self::Shortest => "0 bis 5000 mm",
            Self::Longest => "1000 bis 100000 mm",
            Self::Overlap => "100 bis 3000 mm, höchstens ein Drittel der größten Balkenlänge",
            Self::Sheet => "100 bis 20000 mm",
            Self::RowOffset => "0 bis 20000 mm",
            Self::Layer => "mehr als 0 bis 1000 mm",
            Self::Rows => "200 bis 100000 mm",
            Self::Battens => "Breite 10 bis 1000 mm, Abstand von Breite plus 10 bis 5000 mm",
            Self::Element => {
                "Breite und Länge 300 bis 100000 mm, Gewicht 1 bis 1000000 kg, 0 für beliebig, und Platten 0 bis 1000 mm über den Stoß"
            }
        }
    }
}

impl FloorError {
    /// The same message in German, in a carpenter's words.
    pub fn german(&self) -> String {
        match self {
            Self::NotFinite => "Eine Zahl ist unendlich oder keine Zahl.".to_owned(),
            Self::TooLarge => {
                "Eine Höhe oder Lage ist zu groß; erlaubt sind höchstens 10000000 mm (10 km) von null.".to_owned()
            }
            Self::TooFewCorners => "Der Umriss braucht mindestens drei Ecken.".to_owned(),
            Self::TooManySides(count) => {
                format!("Der Umriss hat {count} Seiten, möglich sind höchstens {MAX_SIDES}.")
            }
            Self::SideCount { corners, sides } => {
                format!("Der Umriss hat {corners} Ecken, aber Nummern für {sides} Seiten.")
            }
            Self::ShortSide { side, length } => {
                let length = format!("{length:.2}").replace('.', ",");
                format!("Seite {side} ist nur {length} mm lang.")
            }
            Self::Crossing => "Der Umriss kreuzt oder berührt sich selbst.".to_owned(),
            Self::TooLong => {
                format!("Die Decke ist länger als {:.0} m.", MAX_EXTENT / 1000.0)
            }
            Self::Direction => "Die Balken brauchen eine Richtung im Grundriss.".to_owned(),
            Self::Outside {
                measure,
                value,
                low,
                high,
            } => format!(
                "{} ist {} mm; erlaubt ist von {} bis {} mm.",
                measure.german(),
                plain(*value),
                plain(*low),
                plain(*high)
            ),
            Self::Measure(measure) => format!(
                "{} ist nicht brauchbar; erlaubt ist {}.",
                measure.german(),
                measure.allowed()
            ),
            Self::TooManyLayers => {
                format!("Auf und unter den Balken sind jeweils höchstens {MAX_LAYERS} Schichten möglich.")
            }
            Self::LayerKind => {
                "Eine Decke kann Schichten aus Platten, Lattung, Dämmung, Folie und Luft haben, aber kein Ständerwerk."
                    .to_owned()
            }
            Self::TooManyWalls => {
                format!("Eine Decke kann höchstens {MAX_WALLS} Wände kennen.")
            }
            Self::Wall(id) => format!(
                "Die Wand {id} ist für die Decke nicht brauchbar: Lage oder Dicke stimmen nicht, oder sie kommt doppelt vor."
            ),
            Self::Rim => {
                "Hinter einer so breiten Randbohle lässt der Umriss keinen Platz für Balken."
                    .to_owned()
            }
            Self::TooManyOpenings => {
                format!("Eine Decke kann höchstens {MAX_OPENINGS} Öffnungen haben.")
            }
            Self::DuplicateOpening(id) => format!("Die Öffnung {id} kommt doppelt vor."),
            Self::OpeningSize(id) => {
                format!("Die Öffnung {id} braucht eine Länge und eine Breite von mindestens 1 mm.")
            }
            Self::OpeningTurned(id) => {
                format!("Die Öffnung {id} muss rechtwinklig zu den Balken liegen.")
            }
            Self::OpeningOutside(id) => {
                format!("Die Öffnung {id} ragt mit ihrem Abstand über den Rand der Decke hinaus.")
            }
            Self::OpeningNearEdge { opening, needed } => format!(
                "Zwischen der Öffnung {opening} und dem Rand der Decke ist kein Platz für den Balken daneben: {needed:.0} mm frei lassen oder die Öffnung bis an den Rand führen."
            ),
            Self::OpeningsTooClose { first, second } => format!(
                "Die Öffnungen {first} und {second} liegen so nah beieinander, dass sich ihre Wechsel im Weg sind."
            ),
            Self::TooManyGirders => {
                format!("Eine Decke kann höchstens {MAX_GIRDERS} Unterzüge haben.")
            }
            Self::DuplicateGirder(id) => format!("Der Unterzug {id} kommt doppelt vor."),
            Self::GirderSize(id) => format!(
                "Die Maße von Unterzug {id} sind nicht brauchbar: Länge, Querschnitt oder Querschnitt, Abstand und Fuß der Stützen."
            ),
            Self::GirderTurned(id) => format!(
                "Der Unterzug {id} muss quer zu den Balken laufen, damit sie darin hängen können."
            ),
            Self::GirderLow(id) => format!(
                "Der Unterzug {id} ist niedriger als die Balken, die darin hängen sollen."
            ),
            Self::GirderNowhere(id) => format!(
                "Unter den Balken ist zu wenig Platz für Unterzug {id}. Den Unterzug oder die Wand in seinem Weg verschieben."
            ),
            Self::GirderInOpening { girder, opening } => {
                format!("Der Unterzug {girder} läuft durch die Öffnung {opening}.")
            }
            Self::GirdersCross { first, second } => {
                format!("Die Unterzüge {first} und {second} sind sich im Weg.")
            }
            Self::PostsTooShort(id) => format!(
                "Unter dem Unterzug {id} ist keine Höhe für Stützen: Ihr Fuß liegt zu hoch."
            ),
            Self::Joints => format!(
                "Eine Decke kann höchstens {MAX_JOINTS} Elementstöße haben, jeder mit eigener Nummer."
            ),
            Self::TooManyParts => format!(
                "Aus diesen Werten entstünden mehr als {MAX_PARTS} Teile; der Balkenabstand muss größer sein."
            ),
            Self::Unsolved => "Mit diesen Werten lässt sich die Decke nicht berechnen; es hilft, eine Ecke oder eine Öffnung etwas zu verschieben.".to_owned(),
        }
    }
}

/// Something the carpenter should know about a floor that was built.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// So many joists were shorter than allowed and are left out.
    ShortJoists(usize),
    /// So many timbers are longer than the longest joist, and no wall is there on which pieces could meet.
    LongJoists(usize),
    /// Joists whose pieces meet blunt over a wall although they should lie side by side or be spliced: there is no room.
    /// The middle of each, measured from the first edge.
    Butted(Vec<f64>),
    /// Joists that lie on a wall at their end, but with too little to rest on: they need a hanger. The middle of each,
    /// measured from the first edge, and how much of it lies on the wall.
    ShortBearings(Vec<(f64, f64)>),
    /// The floor is too narrow for a timber along these askew sides, by number and length.
    NarrowSides(Vec<(u32, f64)>),
    /// So many ends of a girder lie on nothing.
    GirderEnds { girder: u32, ends: usize },
    /// A girder is longer than the longest joist, and nothing is under it on which pieces could meet.
    LongGirder(u32),
    /// A stretch without sufficient bearing for any joist.
    ShortGirderBearing(u32),
    /// A line kept only to read an existing drawing.
    NoGirderBearing(u32),
    /// It crosses an opening below the joists.
    GirderUnderOpening { girder: u32, opening: u32 },
    /// A divided floor also ends over these walls and girders, along the joists.
    Rows { walls: Vec<u32>, girders: Vec<u32> },
    /// This element is larger than the limits allow, by its place in [`crate::FloorOutput::elements`]; none if the
    /// floor is in one piece.
    TooLarge {
        element: Option<usize>,
        width: f64,
        length: f64,
        weight: f64,
        /// Whether one more joint could lie in it.
        has_room: bool,
    },
    /// The limits need more than [`frato_wall::MAX_BY_LIMIT`] joints, so all elements are larger.
    TooManyJoints,
    /// A joint cannot be where it was put, measured from the first edge: it is somewhere else, or nowhere.
    NoRoom {
        joint: u32,
        from: f64,
        to: Option<f64>,
    },
}
