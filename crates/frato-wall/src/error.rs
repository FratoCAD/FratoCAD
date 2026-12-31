use std::fmt;

use crate::model::{OpeningId, WallId};

/// Why a set of walls cannot be built. `Display` gives the English text, [`WallError::german`]
/// the German one. Nothing is built when one of these is returned.
#[derive(Debug, Clone, PartialEq)]
pub enum WallError {
    RoofProfile(WallId),
    ObliqueTee {
        host: WallId,
        guest: WallId,
    },
    NotFinite {
        what: &'static str,
    },
    OutOfRange {
        what: &'static str,
    },
    /// A measure in millimetres outside its limits; says the value and the limits.
    OutsideLimits {
        what: &'static str,
        value: f64,
        low: f64,
        high: f64,
    },
    /// Start and end of a wall lie (nearly) on one point.
    NoLength {
        wall: WallId,
        length: f64,
    },
    DuplicateWall(WallId),
    DuplicateOpening(OpeningId),
    TooMany {
        what: &'static str,
    },
    UnknownWall {
        opening: OpeningId,
        wall: WallId,
    },
    WallTooShort {
        wall: WallId,
        length: f64,
        needed: f64,
    },
    WallTooLow {
        wall: WallId,
    },
    NoLayers(WallId),
    LayerWithoutThickness {
        wall: WallId,
        layer: usize,
    },
    BadRule {
        wall: WallId,
        what: &'static str,
    },
    OpeningBeyondWall {
        opening: OpeningId,
        wall: WallId,
    },
    OpeningsOverlap {
        first: OpeningId,
        second: OpeningId,
    },
    /// The heights over each other, from the sill of the opening to the top plates, and that of the wall
    /// over the opening.
    OpeningTooHigh {
        opening: OpeningId,
        sill: f64,
        height: f64,
        lintel: f64,
        plates: f64,
        wall: f64,
    },
    SillTooLow {
        opening: OpeningId,
    },
    OpeningTooClose {
        opening: OpeningId,
        other: Option<OpeningId>,
    },
    LintelDoesNotFit {
        opening: OpeningId,
    },
    /// There is no room for a part of a drawn detail.
    DrawnDoesNotFit {
        wall: WallId,
        opening: Option<OpeningId>,
        part: String,
    },
    FramingDepth {
        wall: WallId,
    },
    SharpCorner {
        first: WallId,
        second: WallId,
    },
    /// Two walls leave one point along one line: `upper`, made later, lies on `lower`.
    LiesOn {
        lower: WallId,
        upper: WallId,
        /// How far both run together: the length of the shorter one.
        overlap: f64,
        equal: bool,
    },
    BlockingOutside {
        wall: WallId,
        height: f64,
    },
    /// The opening reaches through the plate between the wall and the gable that stands on it.
    OpeningAcrossPlate {
        opening: OpeningId,
        height: f64,
    },
    TooManyParts {
        wall: WallId,
        limit: usize,
    },
    Geometry(String),
}

/// An opening that is lower is none.
const LEAST_HEIGHT: f64 = 100.0;

impl WallError {
    /// The same message in German, in a carpenter's words.
    pub fn german(&self) -> String {
        match self {
            Self::NotFinite { what } => format!("{} ist keine Zahl.", german_name(what)),
            Self::ObliqueTee { host, guest } => format!(
                "Wand {0} trifft Wand {1} schräg und deckt deren Putzschicht nicht von unten bis oben. So lässt sie sich dort nicht einlassen. Es geht ohne die Putzschicht auf dieser Seite von Wand {1}, oder wenn Fuß und Kopf von Wand {0} so weit reichen wie die Putzschicht.",
                guest.0, host.0
            ),
            Self::RoofProfile(wall) => format!(
                "Wand {}: Der gespeicherte Querschnitt passt nicht zum Dachprofil. Mit top=roof neu anpassen oder feste Höhe wählen.",
                wall.0
            ),
            Self::OutOfRange { what } => {
                format!(
                    "{} liegt außerhalb des erlaubten Bereichs.",
                    german_name(what)
                )
            }
            Self::OutsideLimits {
                what,
                value,
                low,
                high,
            } => format!(
                "{} ist {} mm; erlaubt ist von {} bis {} mm.",
                german_name(what),
                plain(*value),
                plain(*low),
                plain(*high)
            ),
            Self::NoLength { wall, length } if *length < 0.001 => format!(
                "Wand {} hat keine Länge: Anfang und Ende liegen auf demselben Punkt.",
                wall.0
            ),
            Self::NoLength { wall, length } => format!(
                "Wand {} ist nur {} mm lang; Anfang und Ende liegen fast auf demselben Punkt (mindestens 1 mm Abstand).",
                wall.0,
                plain(*length)
            ),
            Self::DuplicateWall(id) => format!("Die Wand {} kommt doppelt vor.", id.0),
            Self::DuplicateOpening(id) => format!("Die Öffnung {} kommt doppelt vor.", id.0),
            Self::TooMany { what } => format!("Zu viele {}.", german_name(what)),
            Self::UnknownWall { opening, wall } => format!(
                "Die Öffnung {} gehört zu Wand {}, die es nicht gibt.",
                opening.0, wall.0
            ),
            Self::WallTooShort {
                wall,
                length,
                needed,
            } => format!(
                "Wand {} ist mit {length:.0} mm zu kurz; mindestens {needed:.0} mm (zwei Ständer) nötig.",
                wall.0
            ),
            Self::WallTooLow { wall } => format!(
                "Wand {} ist zu niedrig für Schwelle, Rähm und einen Ständer dazwischen.",
                wall.0
            ),
            Self::NoLayers(wall) => format!("Wand {} hat keinen Aufbau (keine Schicht).", wall.0),
            Self::LayerWithoutThickness { wall, layer } => {
                format!("Schicht {} von Wand {} hat keine Dicke.", layer + 1, wall.0)
            }
            Self::BadRule { wall, what } => {
                format!(
                    "Wand {}: {} ist nicht brauchbar.",
                    wall.0,
                    german_name(what)
                )
            }
            Self::OpeningBeyondWall { opening, wall } => format!(
                "Die Öffnung {} ragt über die Wand {} hinaus.",
                opening.0, wall.0
            ),
            Self::OpeningsOverlap { first, second } => format!(
                "Die Öffnungen {} und {} überschneiden sich.",
                first.0, second.0
            ),
            Self::OpeningTooHigh {
                opening,
                sill,
                height,
                lintel,
                plates,
                wall,
            } => {
                let sum = sill + height + lintel + plates;
                let most = (height + wall - sum).floor();
                let most = if most >= LEAST_HEIGHT {
                    format!("Mit dieser Brüstung passt sie bis {most:.0} Höhe.")
                } else {
                    "Mit dieser Brüstung passt keine Öffnung; eine niedrigere hilft.".to_owned()
                };
                format!(
                    "Die Öffnung {} ist zu hoch: Brüstung {sill:.0}, Öffnung {height:.0}, Sturz {lintel:.0} und Rähm {plates:.0} sind zusammen {sum:.0}, die Wand ist dort {wall:.0} hoch. {most}",
                    opening.0
                )
            }
            Self::SillTooLow { opening } => format!(
                "Die Brüstung der Öffnung {} ist zu niedrig: weder Platz für den Brüstungsriegel noch bis zum Boden.",
                opening.0
            ),
            Self::OpeningTooClose { opening, other } => match other {
                Some(other) => format!(
                    "Die Öffnungen {} und {} liegen zu nah beieinander für ihre Ständer.",
                    opening.0, other.0
                ),
                None => format!(
                    "Die Öffnung {} liegt zu nah am Wandende oder an einem Anschluss für ihre Ständer.",
                    opening.0
                ),
            },
            Self::LintelDoesNotFit { opening } => format!(
                "Der Sturz über der Öffnung {} passt nicht in die Ständertiefe.",
                opening.0
            ),
            Self::DrawnDoesNotFit {
                wall,
                opening,
                part,
            } => {
                let place = match opening {
                    Some(opening) => format!("in die Öffnung {}", opening.0),
                    None => format!("an die Ecke von Wand {}", wall.0),
                };
                format!("Das gezeichnete Detail passt nicht {place}: Für „{part}“ ist kein Platz.")
            }
            Self::FramingDepth { wall } => format!(
                "Wand {}: Die Ständertiefe ist größer als die Dicke der Schicht.",
                wall.0
            ),
            Self::SharpCorner { first, second } => format!(
                "Die Wände {} und {} laufen fast gegeneinander zurück; das ist keine Ecke.",
                first.0, second.0
            ),
            Self::LiesOn {
                lower,
                upper,
                overlap,
                equal,
            } => {
                if *equal {
                    format!(
                        "Wand {} liegt genau auf Wand {}; eine der beiden ist zu viel.",
                        upper.0, lower.0
                    )
                } else {
                    format!(
                        "Wand {} liegt auf Wand {}: Beide laufen vom selben Punkt aus {} mm weit in einer Linie.",
                        upper.0,
                        lower.0,
                        plain(*overlap)
                    )
                }
            }
            Self::BlockingOutside { wall, height } => format!(
                "Wand {}: Der Riegel auf {height:.0} mm liegt nicht zwischen Schwelle und Rähm.",
                wall.0
            ),
            Self::OpeningAcrossPlate { opening, height } => format!(
                "Die Öffnung {} reicht über das Rähm auf {height:.0} mm hinweg; sie muss darunter enden oder darüber beginnen.",
                opening.0
            ),
            Self::TooManyParts { wall, limit } => format!(
                "Wand {} würde mehr als {limit} Teile ergeben; das ist nicht sinnvoll.",
                wall.0
            ),
            Self::Geometry(text) => format!("Die Form ist nicht brauchbar: {text}"),
        }
    }
}

fn german_name(what: &str) -> &str {
    match what {
        "bearing layer" => "tragende Schicht",
        "oblique tee" => "schräger T-Anschluss",
        "cross slope" => "Querneigung der Massivschicht",
        "solid course" => "Massivschicht",
        "start point" => "Der Anfangspunkt",
        "end point" => "Der Endpunkt",
        "height" => "Die Höhe",
        "base height" => "Die Fußhöhe",
        "length" => "Die Länge",
        "thickness" => "Die Dicke",
        "layer offset" => "Ein Schichtversatz",
        "layer at an opening" => "Das Ende einer Schicht an einer Öffnung",
        "position" => "Die Lage",
        "width" => "Die Breite",
        "sill height" => "Die Brüstungshöhe",
        "tolerance" => "Die Toleranz",
        "walls" => "Wände",
        "layers" => "Schichten",
        "openings" => "Öffnungen",
        "stud width" => "Die Ständerbreite",
        "stud depth" => "Die Ständertiefe",
        "stud spacing" => "Der Ständerabstand",
        "plate height" => "Die Höhe von Schwelle und Rähm",
        "top plates" => "Die Zahl der Rähme",
        "lintel section" => "Der Sturzquerschnitt",
        "lintel pieces" => "Die Zahl der Sturzhölzer",
        "sill thickness" => "Die Dicke des Brüstungsriegels",
        "studs beside openings" => "Die Zahl der Ständer neben Öffnungen",
        "joints between elements" => "Eine Angabe zu den Stößen der Elemente",
        "joints between elements of a roof" => "Eine Angabe zu den Dachstößen",
        "studs at an end" => "Die Zahl oder der Abstand der Randständer",
        "nailing base" => "Die Nagelbasis",
        "plates" => "Die Zahl oder die Dicke von Schwelle oder Rähm",
        "drawn detail" => "Ein gezeichnetes Detail",
        "minimum clear distance" => "Der Mindestabstand",
        "blocking height" => "Die Riegelhöhe",
        "upper edge" => "Der Verlauf der Oberkante",
        "lower edge" => "Der Verlauf der Unterkante",
        "sheet size" => "Das Plattenmaß",
        "smallest strip" => "Der kleinste Streifen",
        "row offset" => "Der Versatz der Reihen",
        "batten width" => "Die Lattenbreite",
        "batten spacing" => "Der Lattenabstand",
        "wall" => "Die Wand",
        "grid line" => "Die Rasterlinie",
        other => other,
    }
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

impl fmt::Display for WallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFinite { what } => write!(f, "the {what} is not a number"),
            Self::ObliqueTee { host, guest } => write!(
                f,
                "Wall {0} meets wall {1} at a slant and does not cover its finish from bottom to top, so it cannot be let into it. It works without the finish on that side of wall {1}, or if the foot and the head of wall {0} reach as far as that finish.",
                guest.0, host.0
            ),
            Self::RoofProfile(wall) => write!(
                f,
                "Wall {}: the saved cross slope no longer fits the roof profile. Refit with top=roof or choose a fixed height.",
                wall.0
            ),
            Self::OutOfRange { what } => write!(f, "the {what} is outside the allowed range"),
            Self::OutsideLimits {
                what,
                value,
                low,
                high,
            } => write!(f, "the {what} is {value} mm, allowed is {low} to {high} mm"),
            Self::NoLength { wall, length } => write!(
                f,
                "wall {} is {length} mm long: start and end are on one point",
                wall.0
            ),
            Self::DuplicateWall(id) => write!(f, "wall {} appears twice", id.0),
            Self::DuplicateOpening(id) => write!(f, "opening {} appears twice", id.0),
            Self::TooMany { what } => write!(f, "too many {what}"),
            Self::UnknownWall { opening, wall } => {
                write!(
                    f,
                    "opening {} belongs to wall {}, which does not exist",
                    opening.0, wall.0
                )
            }
            Self::WallTooShort {
                wall,
                length,
                needed,
            } => write!(
                f,
                "wall {} is {length:.0} mm long; it needs at least {needed:.0} mm (two studs)",
                wall.0
            ),
            Self::WallTooLow { wall } => write!(
                f,
                "wall {} is too low for plates and a stud between them",
                wall.0
            ),
            Self::NoLayers(wall) => write!(f, "wall {} has no build-up (no layer)", wall.0),
            Self::LayerWithoutThickness { wall, layer } => {
                write!(f, "layer {} of wall {} has no thickness", layer + 1, wall.0)
            }
            Self::BadRule { wall, what } => write!(f, "wall {}: the {what} is not usable", wall.0),
            Self::OpeningBeyondWall { opening, wall } => {
                write!(f, "opening {} reaches beyond wall {}", opening.0, wall.0)
            }
            Self::OpeningsOverlap { first, second } => {
                write!(f, "openings {} and {} overlap", first.0, second.0)
            }
            Self::OpeningTooHigh {
                opening,
                sill,
                height,
                lintel,
                plates,
                wall,
            } => {
                let sum = sill + height + lintel + plates;
                let most = (height + wall - sum).floor();
                write!(
                    f,
                    "opening {} is too high: sill {sill:.0}, opening {height:.0}, lintel {lintel:.0} and top plates {plates:.0} are {sum:.0} together, the wall is {wall:.0} high there. ",
                    opening.0
                )?;
                if most >= LEAST_HEIGHT {
                    write!(f, "With this sill it can be up to {most:.0} high")
                } else {
                    write!(f, "Nothing fits above this sill; a lower one helps")
                }
            }
            Self::SillTooLow { opening } => write!(
                f,
                "the sill of opening {} is too low: no room for the sill timber and not down to the floor",
                opening.0
            ),
            Self::OpeningTooClose { opening, other } => match other {
                Some(other) => write!(
                    f,
                    "openings {} and {} are too close for their studs",
                    opening.0, other.0
                ),
                None => write!(
                    f,
                    "opening {} is too close to the end of the wall for its studs",
                    opening.0
                ),
            },
            Self::LintelDoesNotFit { opening } => write!(
                f,
                "the lintel above opening {} does not fit the stud depth",
                opening.0
            ),
            Self::DrawnDoesNotFit {
                wall,
                opening,
                part,
            } => {
                let place = match opening {
                    Some(opening) => format!("opening {}", opening.0),
                    None => format!("the corner of wall {}", wall.0),
                };
                write!(
                    f,
                    "the drawn detail does not fit {place}: there is no room for {part:?}"
                )
            }
            Self::FramingDepth { wall } => write!(
                f,
                "wall {}: the stud depth is larger than the layer thickness",
                wall.0
            ),
            Self::SharpCorner { first, second } => write!(
                f,
                "walls {} and {} run almost back on each other; that is no corner",
                first.0, second.0
            ),
            Self::LiesOn {
                lower,
                upper,
                overlap,
                equal,
            } => {
                if *equal {
                    write!(f, "wall {} lies exactly on wall {}", upper.0, lower.0)
                } else {
                    write!(
                        f,
                        "wall {} lies on wall {}: both run {overlap:.0} mm from one point in one line",
                        upper.0, lower.0
                    )
                }
            }
            Self::BlockingOutside { wall, height } => write!(
                f,
                "wall {}: the blocking at {height:.0} mm is not between bottom and top plate",
                wall.0
            ),
            Self::OpeningAcrossPlate { opening, height } => write!(
                f,
                "opening {} reaches across the plate at {height:.0} mm; it has to end below or begin above it",
                opening.0
            ),
            Self::TooManyParts { wall, limit } => {
                write!(f, "wall {} would need more than {limit} parts", wall.0)
            }
            Self::Geometry(text) => write!(f, "unusable shape: {text}"),
        }
    }
}

impl std::error::Error for WallError {}

impl From<frato_geom::GeomError> for WallError {
    fn from(error: frato_geom::GeomError) -> Self {
        Self::Geometry(error.to_string())
    }
}

pub type Result<T> = std::result::Result<T, WallError>;
