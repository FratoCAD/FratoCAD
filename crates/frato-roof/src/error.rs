//! Everything the roof can refuse or remark on, in English (`Display`) and German (`german`).

use frato_wall::{MAX_BY_LIMIT, SHORTEST_ELEMENT};

use crate::layers::{MAX_LAYERS, MAX_PARTS};
use crate::plan::{MAX_PITCH, MAX_SIDES, MIN_CORNER, MIN_PITCH, MIN_SIDE};
use crate::roof::LineKind;

/// What a hole in a roof is for, with its number: the timbers around it and all messages are named after
/// that.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Gap {
    /// A window or a chimney.
    Opening(u32),
    Dormer(u32),
}

impl Gap {
    /// Part of the keys of timbers.
    pub fn key(self) -> String {
        match self {
            Self::Opening(number) => format!("o{number}"),
            Self::Dormer(number) => format!("d{number}"),
        }
    }

    pub fn german(self) -> String {
        match self {
            Self::Opening(number) => format!("Öffnung {number}"),
            Self::Dormer(number) => format!("Gaube {number}"),
        }
    }
}

impl std::fmt::Display for Gap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Opening(number) => write!(f, "opening {number}"),
            Self::Dormer(number) => write!(f, "dormer {number}"),
        }
    }
}

/// What is in the way of a joint between two elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Obstacle {
    /// An opening or a dormer in the slope of a side, with the timbers around it.
    Gap { gap: Gap, side: usize },
    /// The rafter at a verge.
    Verge,
    /// The rafter that stands at the end of a hipped ridge or at a wall.
    Fixed,
    /// A rafter where the joint has to lie between two.
    Rafter,
    /// The end of the slope is nearer than an element is wide.
    End,
    /// Another joint is nearer than that.
    Joint,
}

impl Obstacle {
    pub fn german(self) -> String {
        match self {
            Self::Gap { gap, side } => format!("{} auf Seite {}", gap.german(), side + 1),
            Self::Verge => "der Sparren am Ortgang".to_owned(),
            Self::Fixed => "der Sparren am Ende des Firsts oder an einer Wand".to_owned(),
            Self::Rafter => "ein Sparren".to_owned(),
            Self::End => format!(
                "das Ende der Dachseite (kein Element ist schmaler als {SHORTEST_ELEMENT:.0})"
            ),
            Self::Joint => "ein anderer Stoß".to_owned(),
        }
    }

    #[must_use]
    pub fn renumbered(self, number: impl Fn(usize) -> usize) -> Self {
        match self {
            Self::Gap { gap, side } => Self::Gap {
                gap,
                side: number(side),
            },
            other => other,
        }
    }

    /// All of them in English and in German, one after the other.
    pub fn listed(all: &[Self]) -> (String, String) {
        let (en, de): (Vec<String>, Vec<String>) = all
            .iter()
            .map(|own| (own.to_string(), own.german()))
            .unzip();
        (en.join(", "), de.join(", "))
    }
}

impl std::fmt::Display for Obstacle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Gap { gap, side } => write!(f, "{gap} on side {}", side + 1),
            Self::Verge => write!(f, "the rafter at the verge"),
            Self::Fixed => write!(f, "the rafter at the end of the ridge or at a wall"),
            Self::Rafter => write!(f, "a rafter"),
            Self::End => write!(
                f,
                "the end of the slope (no element is narrower than {SHORTEST_ELEMENT:.0})"
            ),
            Self::Joint => write!(f, "another joint"),
        }
    }
}

/// What makes an element small enough that is larger than wanted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WayOut {
    /// A window moves along the eaves, to the right as seen from outside or, below 0, to the left. Then a joint has
    /// room in the element, at this place from the left end of its side.
    Move {
        opening: u32,
        side: usize,
        by: f64,
        joint: f64,
    },
    /// Limits that let it stay as it is; none where it keeps to its limit.
    Limits {
        widest: Option<f64>,
        heaviest: Option<f64>,
    },
}

/// Why a roof or its timbers could not be worked out. Sides are counted from 1 in the texts and from
/// 0 in the fields.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum RoofError {
    #[error(
        "give a common ceiling height above the eaves and below the finished ridge, with layers between or below the rafters"
    )]
    Ceiling,
    #[error(
        "a change of pitch runs through the ceiling layers; move the ceiling above or below it"
    )]
    CeilingBreak,
    #[error("give the underside height or put middle purlins at the same level on both sides")]
    TieSupport,
    #[error(
        "use every nth pair (n > 0), a setback from zero to less than half the rafter depth, and zero, one or two bolts of positive diameter up to 1000 mm"
    )]
    TieSettings,
    #[error("a number is infinite or not a number")]
    NotFinite,
    #[error("the outline needs at least three corners")]
    TooFewCorners,
    #[error("the outline has {0} sides, at most {max} are possible", max = MAX_SIDES)]
    TooManySides(usize),
    #[error("the outline has {corners} corners but values for {sides} sides")]
    SideCount { corners: usize, sides: usize },
    #[error("the outline crosses or touches itself")]
    Crossing,
    #[error("a courtyard must lie inside the outline and apart from other courtyards")]
    MisplacedCourtyard,
    #[error("side {n} is only {length:.2} mm long; a side needs at least {min} mm", n = side + 1, min = MIN_SIDE)]
    ShortSide { side: usize, length: f64 },
    #[error("sides {a} and {b} meet at less than {min:.0} degrees", a = before + 1, b = after + 1, min = MIN_CORNER.to_degrees())]
    SharpCorner { before: usize, after: usize },
    #[error("side {n}: a pitch must lie between {low:.0} and {high:.0} degrees; a plumb side is a gable", n = side + 1, low = MIN_PITCH.to_degrees(), high = MAX_PITCH.to_degrees())]
    Pitch { side: usize },
    #[error("side {n}: the breaks must rise from the eaves height upwards, at most four of them", n = side + 1)]
    Breaks { side: usize },
    #[error("side {n}: the overhang must not be negative or larger than 5000 mm", n = side + 1)]
    Overhang { side: usize },
    #[error("side {n}: the overhangs of its neighbours leave nothing of it", n = side + 1)]
    OverhangSwallowsSide { side: usize },
    #[error("the overhangs run into each other")]
    OverhangsCross,
    #[error("a height or position is too large")]
    TooLarge,
    #[error("at least one side needs a pitch")]
    OnlyGables,
    #[error("the roof does not close: there are only gables around a part of the outline")]
    NotClosed,
    #[error(
        "the roof cannot be worked out with these values; change a corner, a pitch or a height a little"
    )]
    Unsolved,
    #[error("{0} must be greater than zero and not absurdly large")]
    Measure(Measure),
    /// A measure of the rules outside its limits, in millimetres, with what was given.
    #[error("{measure} is {value} mm, allowed is {low} to {high} mm")]
    Outside {
        measure: Measure,
        value: f64,
        low: f64,
        high: f64,
    },
    #[error("these values would give more than {0} timbers; choose a larger spacing")]
    TooManyMembers(usize),
    #[error("a roof can have at most {0} openings")]
    TooManyOpenings(usize),
    #[error(
        "opening {opening}: width and length must lie between 50 and 10000 mm, its distance to the timbers between 0 and 1000 mm"
    )]
    OpeningSize { opening: u32 },
    #[error(
        "{opening} does not lie in one roof surface together with its headers; move it away from the eaves, the ridge, the verge, a hip or a valley"
    )]
    OpeningOutside { opening: Gap },
    #[error(
        "to the {side} of {opening}, seen from outside, no rafter runs through that could carry the headers; move it or make it smaller",
        side = hand.name()
    )]
    OpeningNoRafter { opening: Gap, hand: Hand },
    #[error(
        "{first} and {second} are too close to each other: leave room for rafters and headers between them, or make one opening of both"
    )]
    OpeningsMeet { first: Gap, second: Gap },
    #[error(
        "dormer {dormer}: possible are a width of 500 to 10000 mm, 300 to 5000 mm of height at the front, an overhang of up to 2000 mm and studs of 20 to 500 mm, with 200 mm between the cheeks"
    )]
    DormerSize { dormer: u32 },
    #[error(
        "the roof of dormer {dormer} has to be flatter than the one it stands on: between 1 and {most:.0} degrees",
        most = steepest.to_degrees().floor().max(1.0)
    )]
    DormerPitch { dormer: u32, steepest: f64 },
    #[error("the gable or hipped roof of dormer {dormer} can have a pitch of 5 to 75 degrees")]
    DormerRoofPitch { dormer: u32 },
    #[error(
        "the hips of dormer {dormer} would not meet before the main roof; with this width and these pitches its front has to be at least {least:.0} mm high",
        least = least.ceil()
    )]
    DormerNoRidge { dormer: u32, least: f64 },
    #[error(
        "the front of dormer {dormer} is too low: under its rafters it has to be at least {least:.0} mm high",
        least = least.ceil()
    )]
    DormerTooLow { dormer: u32, least: f64 },
    #[error(
        "dormers {first} and {second} are too close to each other: from middle to middle they need at least {least:.0} mm, with room for the cheeks, the eaves over them and the layers of the roof",
        least = least.ceil()
    )]
    DormersMeet { first: u32, second: u32, least: f64 },
    #[error(
        "dormer {dormer} is too close to the verge: the middle of its front needs at least {least:.0} mm from there, with room for the cheeks, what is on them and the rafters under them",
        least = least.ceil()
    )]
    DormerAtVerge { dormer: u32, least: f64 },
    #[error(
        "dormer {dormer} would reach {by:.0} mm over the ridge; it has to be lower at the front, flatter, or further down",
        by = by.ceil()
    )]
    DormerOverRidge { dormer: u32, by: f64 },
    #[error(
        "the ridge of dormer {dormer} would reach {by:.0} mm over the ridge of the main roof; it has to be lower at the front, narrower, flatter, or further down",
        by = by.ceil()
    )]
    DormerRoofOverRidge { dormer: u32, by: f64 },
    #[error(
        "side {n} cannot end at another roof: both sides beside it have to run straight towards that roof, and at least one of them needs eaves",
        n = side + 1
    )]
    NoStraightEnd { side: usize },
    #[error("the side roof does not run into a surface of the main roof")]
    RoofsApart,
    #[error(
        "the side roof is {by:.0} mm higher than the main roof; it has to be lower or flatter, or the other way round it is the main roof",
        by = by.ceil()
    )]
    SideRoofHigher { by: f64 },
    #[error(
        "the eaves of the side roof lie {by:.0} mm below the lower edge of the main roof; it would run into the wall there",
        by = by.ceil()
    )]
    SideRoofLower { by: f64 },
    #[error("the house of the side roof reaches past the end of the wall it meets")]
    SideRoofBeside,
    #[error("the side roof would reach over a line of the main roof ({kind}); it has to meet a single surface", kind = kind.name())]
    ValleyOver { kind: LineKind },
    #[error("{opening} lies where the side roof ends at the main roof; move one of them")]
    OpeningAtValley { opening: Gap },
    #[error("{opening} lies under the side roof; move one of them")]
    OpeningUnderRoof { opening: Gap },
    #[error(
        "a roof may have at most {MAX_LAYERS} layers on the rafters, and as many between and below them"
    )]
    TooManyLayers,
    #[error(
        "the layers of a roof can be boards, sheets, battens, insulation, membrane and air, but not studs; between the rafters only the last three"
    )]
    LayerKind,
    #[error("the layers between the rafters are {by:.0} mm higher than these; make them thinner (`rooflayers between=…`) or the rafters higher", by = by.ceil())]
    LayersBetween { by: f64 },
    #[error("these layers would give more than {MAX_PARTS} boards, sheets and battens")]
    TooManyLayerParts,
}

/// A side as one sees it from outside, in front of the eaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hand {
    Left,
    Right,
}

impl Hand {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    fn german(self) -> &'static str {
        match self {
            Self::Left => "links",
            Self::Right => "rechts",
        }
    }
}

/// A measure of the rules that was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Measure {
    #[error("the section")]
    Section,
    #[error("the spacing")]
    Spacing,
    #[error("the depth of the birdsmouth")]
    Birdsmouth,
    #[error("the place of a purlin")]
    PurlinPlace,
    #[error("the height of the collar ties")]
    CollarHeight,
    #[error("the height of the eaves cut")]
    EavesFace,
    #[error("the section of the valley board")]
    ValleyBoard,
    #[error("the thickness of a layer")]
    Layer,
    #[error("the gauge of the battens")]
    Gauge,
    #[error("the width, length or spacing of the battens")]
    Batten,
    #[error("the size of the boards")]
    Board,
    #[error("the size of the sheets, their offset or smallest strip")]
    Sheet,
    #[error("the thickness of the walls")]
    Inside,
    #[error("the size of the elements or the place of a joint between them")]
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
    /// What may be given, in millimetres (see the checks of the rules).
    fn allowed(self) -> &'static str {
        match self {
            Self::Section | Self::EavesFace => "mehr als 0 bis 100000 mm",
            Self::Spacing => "mehr als die Sparrenbreite bis 100000 mm",
            Self::Birdsmouth => "mehr als 0, aber weniger als die Sparrenhöhe",
            Self::PurlinPlace => {
                "höchstens 8 Pfetten, jede als Höhe bis 1000000 mm oder als Anteil von 0 bis 1"
            }
            Self::CollarHeight => "höchstens 1000000 mm",
            Self::ValleyBoard => "Dicke 0 bis 300 mm, Breite mehr als 0 bis 2000 mm",
            Self::Layer => "0,1 bis 1000 mm",
            Self::Gauge => {
                "ein Lattmaß von 100 bis 2000 mm, die erste Latte bei 20 bis 2000 mm, die letzte bei 0 bis 2000 mm"
            }
            Self::Batten => {
                "eine Breite von 10 bis 300 mm, eine Länge von 1000 bis 20000 mm und ein Abstand von 100 bis 2000 mm"
            }
            Self::Board => "eine Breite von 40 bis 1000 mm und eine Länge von 1000 bis 20000 mm",
            Self::Sheet => {
                "ein Maß von 100 bis 20000 mm, ein Versatz bis 20000 mm und ein Streifen bis 1000 mm"
            }
            Self::Inside => "0 bis 2000 mm",
            Self::Element => {
                "300 bis 1000000 mm und 1 bis 1000000 kg oder 0 für beliebig, mit höchstens 60 Stößen von Hand"
            }
        }
    }

    fn german(self) -> &'static str {
        match self {
            Self::Section => "Der Querschnitt",
            Self::Spacing => "Der Sparrenabstand",
            Self::Birdsmouth => "Die Kerventiefe",
            Self::PurlinPlace => "Die Lage der Pfette",
            Self::CollarHeight => "Die Höhe der Kehlbalken",
            Self::EavesFace => "Die Höhe des Traufschnitts",
            Self::ValleyBoard => "Der Querschnitt der Kehlbohle",
            Self::Layer => "Die Dicke einer Schicht",
            Self::Gauge => "Das Lattmaß",
            Self::Batten => "Breite, Länge oder Abstand der Latten",
            Self::Board => "Die Größe der Bretter",
            Self::Sheet => "Die Größe der Platten, ihr Versatz oder kleinster Streifen",
            Self::Inside => "Die Dicke der Wände",
            Self::Element => "Die Größe der Elemente oder die Lage eines Stoßes",
        }
    }
}

pub type Result<T> = std::result::Result<T, RoofError>;

/// Frames and planes of a solved roof are sound; if one is not, the values were too extreme.
impl From<frato_geom::GeomError> for RoofError {
    fn from(_: frato_geom::GeomError) -> Self {
        Self::Unsolved
    }
}

impl RoofError {
    pub(crate) fn meeting(a: Gap, b: Gap) -> Self {
        Self::OpeningsMeet {
            first: a.min(b),
            second: a.max(b),
        }
    }

    /// The same error with the sides renumbered, for a caller who counts them in another way.
    #[must_use]
    pub fn renumbered(mut self, number: impl Fn(usize) -> usize) -> Self {
        match &mut self {
            Self::ShortSide { side, .. }
            | Self::Pitch { side }
            | Self::Breaks { side }
            | Self::Overhang { side }
            | Self::OverhangSwallowsSide { side }
            | Self::NoStraightEnd { side } => *side = number(*side),
            Self::SharpCorner { before, after } => {
                (*before, *after) = (number(*before), number(*after));
            }
            _ => {}
        }
        self
    }

    /// The same text in German.
    pub fn german(&self) -> String {
        match self {
            Self::Ceiling => "Gemeinsame Höhe über der Traufe und unter dem fertigen First sowie Schichten zwischen oder unter den Sparren angeben.".to_owned(),
            Self::CeilingBreak => "Der Dachknick liegt im Deckenaufbau. Die Kehldecke höher oder tiefer setzen.".to_owned(),
            Self::TieSupport => "Höhe der Unterkante angeben oder auf beiden Seiten gleich hohe Mittelpfetten setzen.".to_owned(),
            Self::TieSettings => "Jedes n-te Paar (n > 0), Rücksprung ab null und kleiner als die halbe Sparrenhöhe, null bis zwei Bolzen mit positivem Durchmesser bis 1000 mm wählen.".to_owned(),
            Self::NotFinite => "Eine Zahl ist unendlich oder keine Zahl.".to_owned(),
            Self::TooFewCorners => "Der Umriss braucht mindestens drei Ecken.".to_owned(),
            Self::TooManySides(count) => {
                format!("Der Umriss hat {count} Seiten, möglich sind höchstens {MAX_SIDES}.")
            }
            Self::SideCount { corners, sides } => {
                format!("Der Umriss hat {corners} Ecken, aber Werte für {sides} Seiten.")
            }
            Self::Crossing => "Der Umriss kreuzt oder berührt sich selbst.".to_owned(),
            Self::MisplacedCourtyard => {
                "Ein Innenhof muss im Umriss liegen und Abstand zu anderen halten.".to_owned()
            }
            Self::ShortSide { side, length } => format!(
                "Seite {} ist nur {length:.2} mm lang; eine Seite braucht mindestens {MIN_SIDE} mm.",
                side + 1
            ),
            Self::SharpCorner { before, after } => format!(
                "Die Seiten {} und {} treffen sich unter weniger als {:.0} Grad.",
                before + 1,
                after + 1,
                MIN_CORNER.to_degrees()
            ),
            Self::Pitch { side } => format!(
                "Seite {}: Die Dachneigung muss zwischen {:.0} und {:.0} Grad liegen; eine senkrechte Seite ist ein Giebel.",
                side + 1,
                MIN_PITCH.to_degrees(),
                MAX_PITCH.to_degrees()
            ),
            Self::Breaks { side } => format!(
                "Seite {}: Die Knicke müssen über der Traufhöhe liegen und nach oben aufeinander folgen, höchstens vier.",
                side + 1
            ),
            Self::Overhang { side } => format!(
                "Seite {}: Der Überstand darf nicht negativ und nicht größer als 5000 mm sein.",
                side + 1
            ),
            Self::OverhangSwallowsSide { side } => format!(
                "Seite {}: Die Überstände der Nachbarseiten lassen nichts von ihr übrig.",
                side + 1
            ),
            Self::OverhangsCross => "Die Überstände laufen ineinander.".to_owned(),
            Self::TooLarge => {
                "Eine Höhe oder Lage ist zu groß; Ecken und Höhen dürfen höchstens 1000000 mm vom ersten Punkt des Umrisses entfernt sein, dieser höchstens 1000000000 mm von null.".to_owned()
            }
            Self::OnlyGables => "Mindestens eine Seite braucht eine Dachneigung.".to_owned(),
            Self::NotClosed => {
                "Das Dach schließt sich nicht: Um einen Teil des Umrisses stehen nur Giebel."
                    .to_owned()
            }
            Self::Unsolved => {
                "Mit diesen Werten lässt sich das Dach nicht ausmitteln; eine Ecke, eine Neigung oder eine Höhe etwas ändern."
                    .to_owned()
            }
            Self::Outside {
                measure,
                value,
                low,
                high,
            } => format!(
                "{} ist {} mm; erlaubt ist mehr als {} bis {} mm.",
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
            Self::TooManyMembers(limit) => format!(
                "Diese Werte ergäben mehr als {limit} Hölzer; einen größeren Abstand wählen."
            ),
            Self::TooManyOpenings(limit) => {
                format!("Ein Dach kann höchstens {limit} Öffnungen haben.")
            }
            Self::OpeningSize { opening } => format!(
                "Öffnung {opening}: Breite und Länge müssen zwischen 50 und 10000 mm liegen, der Abstand der Hölzer zwischen 0 und 1000 mm."
            ),
            Self::OpeningOutside { opening } => format!(
                "{} liegt mit ihren Wechseln nicht in einer Dachfläche. Sie braucht mehr Abstand zu Traufe, First, Ortgang, Grat oder Kehle.",
                opening.german()
            ),
            Self::OpeningNoRafter { opening, hand } => format!(
                "Von außen gesehen läuft {} von {} kein Sparren durch, der die Wechsel tragen könnte. Verschieben oder kleiner machen hilft.",
                hand.german(),
                opening.german()
            ),
            Self::OpeningsMeet { first, second } => format!(
                "{} und {} liegen zu nah beieinander. Dazwischen braucht es Platz für Sparren und Wechsel; sonst aus beiden eine machen.",
                first.german(),
                second.german()
            ),
            Self::DormerSize { dormer } => format!(
                "Gaube {dormer}: Möglich sind 500 bis 10000 mm Breite, vorn 300 bis 5000 mm Höhe, bis 2000 mm Überstand und Ständer von 20 bis 500 mm. Zwischen den Wangen bleiben mindestens 200 mm."
            ),
            Self::DormerPitch { dormer, steepest } => format!(
                "Das Dach von Gaube {dormer} muss flacher sein als das, auf dem sie steht: zwischen 1 und {:.0} Grad.",
                steepest.to_degrees().floor().max(1.0)
            ),
            Self::DormerTooLow { dormer, least } => format!(
                "Die Front von Gaube {dormer} ist zu niedrig. Unter ihren Sparren muss sie mindestens {:.0} mm hoch sein.",
                least.ceil()
            ),
            Self::DormersMeet {
                first,
                second,
                least,
            } => format!(
                "Gaube {first} und Gaube {second} liegen zu nah beieinander. Von Mitte zu Mitte müssen es mindestens {:.0} mm sein, damit die Wangen, die Traufen darüber und die Dachschichten Platz haben.",
                least.ceil()
            ),
            Self::DormerAtVerge { dormer, least } => format!(
                "Gaube {dormer} ist zu nah am Ortgang. Von der Mitte ihrer Front bis dorthin müssen es mindestens {:.0} mm sein, damit die Wangen mit ihrem Aufbau und die Sparren darunter Platz haben.",
                least.ceil()
            ),
            Self::DormerOverRidge { dormer, by } => format!(
                "Gaube {dormer} reicht {:.0} mm über den First. Sie muss vorn niedriger sein, flacher oder weiter unten.",
                by.ceil()
            ),
            Self::DormerRoofPitch { dormer } => format!(
                "Ein Sattel- oder Walmdach auf Gaube {dormer} kann 5 bis 75 Grad Neigung haben."
            ),
            Self::DormerNoRidge { dormer, least } => format!(
                "Die Grate von Gaube {dormer} würden sich nicht vor dem Hauptdach treffen. Bei dieser Breite und diesen Neigungen muss die Front mindestens {:.0} mm hoch sein.",
                least.ceil()
            ),
            Self::DormerRoofOverRidge { dormer, by } => format!(
                "Der First von Gaube {dormer} reicht {:.0} mm über den First des Hauptdachs. Sie muss vorn niedriger sein, schmaler, flacher oder weiter unten.",
                by.ceil()
            ),
            Self::NoStraightEnd { side } => format!(
                "Seite {} kann nicht an ein anderes Dach anschließen: Die beiden Seiten daneben müssen gerade auf dieses Dach zulaufen, und mindestens eine davon braucht eine Traufe.",
                side + 1
            ),
            Self::RoofsApart => {
                "Das Nebendach läuft nicht auf eine Fläche des Hauptdachs zu.".to_owned()
            }
            Self::SideRoofHigher { by } => format!(
                "Das Nebendach ist {:.0} mm höher als das Hauptdach. Es muss niedriger oder flacher sein; oder es ist umgekehrt das Hauptdach.",
                by.ceil()
            ),
            Self::SideRoofLower { by } => format!(
                "Die Traufe des Nebendachs liegt {:.0} mm unter der Dachkante des Hauptdachs. Es liefe dort gegen die Wand.",
                by.ceil()
            ),
            Self::SideRoofBeside => {
                "Das Haus unter dem Nebendach steht über das Ende der Wand hinaus, an die es stößt."
                    .to_owned()
            }
            Self::ValleyOver { kind } => format!(
                "Das Nebendach liefe über eine Linie des Hauptdachs ({}). Es muss auf eine einzige Dachfläche treffen.",
                kind.german()
            ),
            Self::OpeningAtValley { opening } => format!(
                "{} liegt dort, wo das Nebendach am Hauptdach endet. Eines von beiden verschieben.",
                opening.german()
            ),
            Self::OpeningUnderRoof { opening } => format!(
                "{} liegt unter dem Nebendach. Eines von beiden verschieben.",
                opening.german()
            ),
            Self::TooManyLayers => format!(
                "Ein Dach kann höchstens {MAX_LAYERS} Schichten auf den Sparren haben und ebenso viele dazwischen und darunter."
            ),
            Self::LayerKind => {
                "Die Schichten eines Daches können Schalung, Platten, Lattung, Dämmung, Folie und Luft sein, aber keine Ständer. Zwischen den Sparren gehen nur die letzten drei."
                    .to_owned()
            }
            Self::LayersBetween { by } => format!(
                "Die Schichten zwischen den Sparren sind {:.0} mm höher als diese. Mach sie dünner (`dachaufbau dazwischen=…`) oder die Sparren höher.",
                by.ceil()
            ),
            Self::TooManyLayerParts => format!(
                "Diese Schichten ergäben mehr als {MAX_PARTS} Bretter, Platten und Latten."
            ),
        }
    }
}

/// Something the caller should show although the roof was worked out.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Note {
    #[error("ceiling: up to {widest:.0} mm without a tie; check backing and sheet joints")]
    CeilingSpan { widest: f64 },
    #[error("sides {a} and {b}, station {station}: no tie ({en})",a=first+1,b=second+1)]
    TieOmitted {
        first: usize,
        second: usize,
        station: usize,
        en: String,
        de: String,
    },
    #[error("side {n} gets no roof surface, the roof ends below its eaves height", n = side + 1)]
    SideWithoutSurface { side: usize },
    #[error("a sloping ridge gets no ridge timber; the rafters are cut plumb along it")]
    SlopingRidge,
    #[error(
        "at one place there is no room for a purlin, a ridge board or a hip or valley rafter; it was left out"
    )]
    NoRoom,
    #[error("some rafters do not touch a purlin they pass over and get no birdsmouth on it")]
    RafterOffPurlin,
    /// The sides of the rafters with the length of their seat, and the least width of the purlin that would do for
    /// all.
    #[error(
        "seat on the ridge purlin below 30 mm: {}. {}{}",
        listed(seats, ["side", "none"]),
        if has_none(seats) { "Rafters without one have no notch there and have to be held at the ridge. " } else { "" },
        match width {
            Some(width) => format!("With a ridge purlin {width:.0} mm wide both sides would have 30 mm"),
            None => "No width up to 300 mm gives both sides 30 mm".to_owned(),
        }
    )]
    ShortSeats {
        seats: Vec<(usize, f64)>,
        width: Option<f64>,
    },
    #[error(
        "rafters cut to less than half of their height by a purlin of the next surface: {count}"
    )]
    DeepNotch { count: usize },
    #[error(
        "rafters that run into an inner corner of the roof edge or of a wall and end there: {count}; look at them"
    )]
    InnerCorner { count: usize },
    #[error("collar ties run into a purlin; choose another height")]
    CollarHitsPurlin,
    #[error("no pair of rafters reaches the height of the collar ties")]
    NoCollar,
    #[error("rafters shorter than {limit:.0} mm were left out: {count}")]
    ShortRafters { count: usize, limit: f64 },
    #[error(
        "without a wall plate the hip and valley rafters lie on the wall and are lower than given for that: {count}, the lowest {height:.0} mm high"
    )]
    LowerHips { count: usize, height: f64 },
    #[error(
        "{opening} only just cuts a rafter; {by:.0} mm further to the {side}, seen from outside, it stays whole",
        by = by.ceil(),
        side = hand.name()
    )]
    RafterGrazed { opening: Gap, by: f64, hand: Hand },
    #[error("beside {opening} there is no room for a second rafter")]
    NoSecondRafter { opening: Gap },
    #[error("a purlin runs through {opening}; move one of them")]
    PurlinInOpening { opening: Gap },
    #[error("pairs of rafters without a collar tie because an opening lies at its height: {count}")]
    NoTieAtOpening { count: usize },
    #[error(
        "the front of dormer {dormer} stands {by:.0} mm in front of the wall, over the eaves",
        by = by.ceil()
    )]
    DormerBeforeWall { dormer: u32, by: f64 },
    /// In front of the front or beside the cheeks, where no plate is under them.
    #[error(
        "jack rafters of dormer {dormer} that hang on the hip rafter alone, with no plate under them: {count}; screw them to it and to a fascia at the eaves"
    )]
    HangingJacks { dormer: u32, count: usize },
    #[error(
        "end on the main roof and need a support there, such as a post: {}",
        purlins([*ridge, *middle], ["ridge purlin", "ridge purlins"], ["middle purlin", "middle purlins"], " and ")
    )]
    PurlinOnRoof { ridge: usize, middle: usize },
    #[error(
        "the side roof lies lower than the main roof before its wall; rafters of the main roof that have no tail there: {count}"
    )]
    NoTails { count: usize },
    #[error(
        "rafters of the side roof that would stand in the outer layers of the wall at the main roof, with no plate under them, were left out: {count}; the battens run further without a rafter there, so look at what they and the other rafters carry"
    )]
    InLayers { count: usize },
    #[error(
        "rafters of the side roof that carry a header stay in the outer layers of the wall at the main roof, with no plate under them: {count}"
    )]
    HeaderInLayers { count: usize },
    #[error(
        "first batten flush with the eaves: its upper edge is one batten width away ({width} mm instead of {first} mm)"
    )]
    FirstBatten { first: f64, width: f64 },
    #[error(
        "battens {thickness:.0} mm thick usually carry over rafters up to {carries:.0} mm apart; here it is {widest:.0} mm"
    )]
    WeakBattens {
        thickness: f64,
        carries: f64,
        widest: f64,
    },
    /// Boards and battens above the rafters that reach further beyond their last support than [`crate::LONGEST_END`].
    #[error(
        "{} on {} {}",
        ends(*boards, *battens, [["board", "boards"], ["batten", "battens"]], "and"),
        places(sides, dormers, ["side", "dormer"]),
        if boards + battens == 1 {
            format!("ends {longest:.0} mm beyond the last timber below it; put a piece of timber under the end there")
        } else {
            format!("end up to {longest:.0} mm beyond the last timber below them; put a piece of timber under the ends there")
        }
    )]
    LooseEnds {
        boards: usize,
        battens: usize,
        longest: f64,
        sides: Vec<usize>,
        dormers: Vec<u32>,
    },
    #[error(
        "the rafters of dormer {dormer} are {height:.0} mm high, {between:.0} mm of insulation do not fit between them{}",
        left_out_there(left_out, "; left out there: ")
    )]
    LowDormerRafters {
        dormer: u32,
        height: f64,
        between: f64,
        /// Layers that find no room at all.
        left_out: Vec<String>,
    },
    /// Its place in the list of elements; none for a roof in one piece.
    #[error(
        "{} is {width:.0} mm wide and weighs {weight:.0} kg, which is more than allowed{}{}",
        element.map_or_else(|| "the slope".to_owned(), |own| format!("element {}", own + 1)),
        if *has_room { "" } else { "; there is no room for a joint that would make it smaller" },
        if in_way.is_empty() { String::new() } else { format!("; in the way: {}", Obstacle::listed(in_way).0) }
    )]
    ElementTooLarge {
        element: Option<usize>,
        width: f64,
        weight: f64,
        /// Whether one more joint could lie in it.
        has_room: bool,
        /// The openings and dormers in it, if none could.
        in_way: Vec<Obstacle>,
        /// Some of them are on the other side of the ridge, and count because the rafters stand in pairs.
        is_tied: bool,
    },
    /// All its elements are larger than the limits allow.
    #[error("the slope of side {} would need more than {MAX_BY_LIMIT} joints for these limits", side + 1)]
    TooManyElements { side: usize },
    #[error(
        "the slope of side {n} is {length:.0} mm long, elements may have {longest:.0} mm; a roof is not divided across its slope",
        n = side + 1
    )]
    SlopeTooLong {
        side: usize,
        length: f64,
        longest: f64,
    },
    /// Places along the side from its left end, as seen from outside.
    #[error(
        "there is no room on side {n} at {from:.0} mm for joint {joint}; {}",
        to.map_or_else(|| "it is left out".to_owned(), |to| format!("it lies at {to:.0} mm now")),
        n = side + 1
    )]
    JointMoved {
        joint: u32,
        side: usize,
        from: f64,
        to: Option<f64>,
    },
    /// It has no room on the other side of the ridge.
    #[error(
        "the joint with the number {joint} lies on side {n} only; in the way opposite: {}",
        Obstacle::listed(in_way).0,
        n = side + 1
    )]
    JointOnOneSide {
        joint: u32,
        side: usize,
        in_way: Vec<Obstacle>,
    },
    #[error(
        "the joint with the number {joint} lies on both sides of the ridge, as the rafters stand in pairs there"
    )]
    JointOnBothSides { joint: u32 },
}

/// Sides as texts count them, with the whole millimetres that are there. The words are for a side and for no seat.
fn listed(seats: &[(usize, f64)], [side, none]: [&str; 2]) -> String {
    let seats = seats.iter().map(|(index, length)| {
        let length = if *length < 1.0 {
            none.to_owned()
        } else {
            format!("{:.0} mm", (length + 1e-6).floor())
        };
        format!("{side} {} {length}", index + 1)
    });
    seats.collect::<Vec<_>>().join(", ")
}

/// `3 boards and 1 batten`, by the words for one and for more of them.
fn ends(boards: usize, battens: usize, words: [[&str; 2]; 2], and: &str) -> String {
    let counts = [boards, battens].into_iter().zip(words);
    let parts = counts.filter(|(count, _)| *count > 0);
    let parts = parts.map(|(count, [one, more])| {
        let word = if count == 1 { one } else { more };
        format!("{count} {word}")
    });
    parts.collect::<Vec<_>>().join(&format!(" {and} "))
}

fn places(sides: &[usize], dormers: &[u32], [side, dormer]: [&str; 2]) -> String {
    let sides = sides.iter().map(|index| format!("{side} {}", index + 1));
    let dormers = dormers.iter().map(|id| format!("{dormer} {id}"));
    sides.chain(dormers).collect::<Vec<_>>().join(", ")
}

fn has_none(seats: &[(usize, f64)]) -> bool {
    seats.iter().any(|(_, length)| *length < 1.0)
}

/// How many of ridge and middle purlins, without those that there are none of.
fn purlins(counts: [usize; 2], ridge: [&str; 2], middle: [&str; 2], and: &str) -> String {
    let each = counts.into_iter().zip([ridge, middle]);
    let each = each.filter(|(count, _)| *count > 0);
    let each =
        each.map(|(count, [one, more])| format!("{count} {}", if count == 1 { one } else { more }));
    each.collect::<Vec<_>>().join(and)
}

fn left_out_there(layers: &[String], words: &str) -> String {
    let layers = layers.join(", ");
    if layers.is_empty() {
        layers
    } else {
        format!("{words}{layers}")
    }
}

impl Note {
    /// The same note with the sides renumbered, as [`RoofError::renumbered`] does.
    #[must_use]
    pub fn renumbered(mut self, number: impl Fn(usize) -> usize) -> Self {
        match &mut self {
            Self::TieOmitted { first, second, .. } => {
                *first = number(*first);
                *second = number(*second);
            }
            Self::SideWithoutSurface { side }
            | Self::SlopeTooLong { side, .. }
            | Self::JointMoved { side, .. } => *side = number(*side),
            Self::JointOnOneSide { side, in_way, .. } => {
                *side = number(*side);
                in_way
                    .iter_mut()
                    .for_each(|own| *own = own.renumbered(&number));
            }
            Self::ElementTooLarge { in_way, .. } => {
                in_way
                    .iter_mut()
                    .for_each(|own| *own = own.renumbered(&number));
            }
            Self::ShortSeats { seats, .. } => {
                seats.iter_mut().for_each(|(side, _)| *side = number(*side));
            }
            Self::LooseEnds { sides, .. } => {
                sides.iter_mut().for_each(|side| *side = number(*side));
            }
            _ => {}
        }
        self
    }

    /// The same text in German.
    pub fn german(&self) -> String {
        match self {
            Self::TieOmitted {first,second,station,de,..} => format!("Seiten {} und {}, Platz {station}: kein Kehlholz ({de}).",first+1,second+1),
            Self::SideWithoutSurface { side } => format!(
                "Seite {} bekommt keine Dachfläche, das Dach endet unter ihrer Traufhöhe.",
                side + 1
            ),
            Self::SlopingRidge => {
                "Ein steigender First bekommt kein Firstholz; die Sparren sind an ihm senkrecht geschnitten."
                    .to_owned()
            }
            Self::NoRoom => {
                "An einer Stelle ist kein Platz für eine Pfette, eine Firstbohle oder einen Grat- oder Kehlsparren; das Holz wurde weggelassen."
                    .to_owned()
            }
            Self::RafterOffPurlin => {
                "Einige Sparren berühren eine Pfette nicht, über die sie laufen, und bekommen dort keine Kerve."
                    .to_owned()
            }
            Self::ShortSeats { seats, width } => format!(
                "Auflager auf der Firstpfette unter 30 mm: {}. {}{}",
                listed(seats, ["Seite", "keines"]),
                if has_none(seats) {
                    "Sparren ohne Auflager haben dort keine Kerve und müssen am First gehalten werden. "
                } else {
                    ""
                },
                match width {
                    Some(width) => format!(
                        "Mit einer {width:.0} mm breiten Firstpfette hätten beide Seiten 30 mm."
                    ),
                    None => "Keine Breite bis 300 mm gibt beiden Seiten 30 mm.".to_owned(),
                }
            ),
            Self::DeepNotch { count } => format!(
                "Sparren, die eine Pfette der Nachbarfläche auf weniger als die halbe Höhe schwächt: {count}."
            ),
            Self::InnerCorner { count } => format!(
                "Sparren, die in eine einspringende Ecke von Dachkante oder Wand laufen und dort enden: {count}. Bitte ansehen."
            ),
            Self::CollarHitsPurlin => {
                "Kehlbalken laufen in eine Pfette; eine andere Höhe wählen.".to_owned()
            }
            Self::NoCollar => {
                "Kein Sparrenpaar reicht bis zur Höhe der Kehlbalken.".to_owned()
            }
            Self::ShortRafters { count, limit } => {
                format!("Sparren unter {limit:.0} mm Länge wurden weggelassen: {count}.")
            }
            Self::LowerHips { count, height } => format!(
                "Ohne Fußpfette liegen Grat- und Kehlsparren auf der Wand. Dafür sind sie niedriger als angegeben: {count}, der niedrigste {height:.0} mm hoch."
            ),
            Self::RafterGrazed { opening, by, hand } => format!(
                "{} schneidet einen Sparren nur am Rand. Von außen gesehen {:.0} mm weiter {} bleibt er ganz.",
                opening.german(),
                by.ceil(),
                hand.german()
            ),
            Self::NoSecondRafter { opening } => {
                format!(
                    "Neben {} ist kein Platz für einen zweiten Sparren.",
                    opening.german()
                )
            }
            Self::PurlinInOpening { opening } => format!(
                "Durch {} läuft eine Pfette. Eine von beiden verschieben.",
                opening.german()
            ),
            Self::NoTieAtOpening { count } => format!(
                "Sparrenpaare ohne Kehlbalken, weil auf seiner Höhe eine Öffnung liegt: {count}."
            ),
            Self::DormerBeforeWall { dormer, by } => format!(
                "Die Front von Gaube {dormer} steht {:.0} mm vor der Wand, über dem Dachüberstand.",
                by.ceil()
            ),
            Self::HangingJacks { dormer, count } => format!(
                "Schifter von Gaube {dormer}, die nur am Gratsparren hängen und kein Rähm unter sich haben: {count}. Dort anschrauben und an der Traufe mit einem Stirnbrett verbinden."
            ),
            Self::PurlinOnRoof { ridge, middle } => format!(
                "Auf dem Hauptdach enden und brauchen dort ein Auflager, etwa einen Pfosten: {}.",
                purlins(
                    [*ridge, *middle],
                    ["Firstpfette", "Firstpfetten"],
                    ["Mittelpfette", "Mittelpfetten"],
                    " und "
                )
            ),
            Self::NoTails { count } => format!(
                "Vor der Wand liegt das Nebendach tiefer als das Hauptdach. Sparren des Hauptdachs, die dort keinen Überstand haben: {count}."
            ),
            Self::InLayers { count } => format!(
                "Sparren des Nebendachs, die in den äußeren Schichten der Wand am Hauptdach stünden, ohne Fußpfette darunter, wurden weggelassen: {count}. Die Latten laufen dort weiter ohne Sparren: bitte ansehen, was sie und die übrigen Sparren tragen."
            ),
            Self::HeaderInLayers { count } => format!(
                "Sparren des Nebendachs, die einen Wechsel tragen, bleiben in den äußeren Schichten der Wand am Hauptdach, ohne Fußpfette darunter: {count}."
            ),
            Self::FirstBatten { first, width } => format!(
                "Erste Latte bündig mit der Traufe: Abstand bis zur Oberkante eine Lattenbreite ({} mm statt {} mm).",
                plain(*width), plain(*first)
            ),
            Self::CeilingSpan {widest} => format!("Kehldecke: bis {widest:.0} mm ohne Kehlbalken. Unterkonstruktion und Plattenstöße prüfen."),
            Self::WeakBattens {
                thickness,
                carries,
                widest,
            } => format!(
                "Latten von {thickness:.0} mm Dicke tragen üblicherweise bei Sparrenabständen bis {carries:.0} mm; hier sind es {widest:.0} mm."
            ),
            Self::LooseEnds {
                boards,
                battens,
                longest,
                sides,
                dormers,
            } => format!(
                "{} auf {} {}",
                ends(*boards, *battens, [["Brett", "Bretter"], ["Latte", "Latten"]], "und"),
                places(sides, dormers, ["Seite", "Gaube"]),
                if boards + battens == 1 {
                    format!(
                        "ragt {longest:.0} mm über das letzte Holz darunter hinaus. Dort ein Holz unter das Ende setzen."
                    )
                } else {
                    format!(
                        "ragen bis zu {longest:.0} mm über das letzte Holz darunter hinaus. Dort ein Holz unter die Enden setzen."
                    )
                }
            ),
            Self::TooManyElements { side } => format!(
                "Die Dachseite {} bräuchte für diese Grenzen mehr als {MAX_BY_LIMIT} Stöße.",
                side + 1
            ),
            Self::ElementTooLarge {
                element,
                width,
                weight,
                has_room,
                in_way,
                ..
            } => {
                let own = element.map_or_else(
                    || "Die Dachseite".to_owned(),
                    |own| format!("Element {}", own + 1),
                );
                let room = if *has_room {
                    ""
                } else {
                    " Für einen Stoß, der das kleiner macht, ist kein Platz."
                };
                let in_way = if in_way.is_empty() {
                    String::new()
                } else {
                    format!(" Im Weg: {}.", Obstacle::listed(in_way).1)
                };
                format!(
                    "{own} ist {width:.0} mm breit und wiegt {weight:.0} kg, das ist mehr als erlaubt.{room}{in_way}"
                )
            }
            Self::SlopeTooLong {
                side,
                length,
                longest,
            } => format!(
                "Die Dachseite {} ist {length:.0} mm lang, Elemente dürfen {longest:.0} mm haben. Quer zu den Sparren wird ein Dach nicht geteilt.",
                side + 1
            ),
            Self::JointMoved {
                joint,
                side,
                from,
                to,
            } => {
                let now = to.map_or_else(
                    || "Er ist weggelassen.".to_owned(),
                    |to| format!("Er liegt jetzt bei {to:.0} mm."),
                );
                format!(
                    "Für Stoß {joint} ist an Seite {} bei {from:.0} mm kein Platz. {now}",
                    side + 1
                )
            }
            Self::JointOnOneSide {
                joint,
                side,
                in_way,
            } => format!(
                "Stoß {joint} liegt nur auf Seite {}. Gegenüber im Weg: {}.",
                side + 1,
                Obstacle::listed(in_way).1
            ),
            Self::JointOnBothSides { joint } => format!(
                "Stoß {joint} liegt auf beiden Seiten des Firsts, weil die Sparren dort in Paaren stehen."
            ),
            Self::LowDormerRafters {
                dormer,
                height,
                between,
                left_out,
            } => format!(
                "Die Sparren von Gaube {dormer} sind {height:.0} mm hoch, {between:.0} mm Dämmung passen nicht dazwischen.{}",
                left_out_there(left_out, " Dort entfällt: ")
            ),
        }
    }
}
