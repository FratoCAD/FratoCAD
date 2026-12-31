//! Everything a stair can refuse or remark on; refusals in English (`Display`) and German (`german`).

use crate::plan::MAX_RISES;

pub type Result<T> = std::result::Result<T, StairError>;

/// Why a stair could not be worked out. Nothing is built then.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum StairError {
    #[error("a number is infinite or not a number")]
    NotFinite,
    #[error("a height or position is too large")]
    TooLarge,
    #[error("the stair needs a direction in plan")]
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
    #[error("a stair can have 2 to {MAX_RISES} rises")]
    Count(u32),
    #[error("a stair that turns needs at least 4 rises")]
    FewForLanding,
    #[error("there can be 2 to {most} rises up to the landing")]
    First { most: u32 },
    #[error("winding steps need closed strings")]
    CutWinding,
    #[error("the stair is too short to turn: its run has to be at least {needed:.0} mm")]
    ShortForWinding { needed: f64 },
    #[error("the stair can turn {least:.0} to {most:.0} mm behind its first front edge")]
    WindingPlace { least: f64, most: f64 },
    #[error("a rise of {rise:.0} mm leaves no room between the treads; choose fewer steps")]
    LowRise { rise: f64 },
    #[error("a going of {going:.0} mm cannot be built, it takes at least {least:.0} mm")]
    ShortGoing { going: f64, least: f64 },
    #[error("the handrail lies too low: there is no room between it and the timber under it")]
    LowRail,
    #[error("the strings are too narrow for these steps: they have to be {needed:.0} mm wide")]
    NarrowString { needed: f64 },
    /// Behind a front edge of winding steps nosing and riser reach past the end of the string they should stand at.
    /// `behind`: how much they take. `works`: one value that is enough by itself, if there is one.
    #[error("{} is too short for {}; {}", tight_place(*place, *length), taken(*behind, *has_riser), enough(*works, *has_riser))]
    NoRoom {
        place: Tight,
        length: f64,
        behind: f64,
        has_riser: bool,
        works: Option<Works>,
    },
    #[error("the stair cannot be worked out with these values")]
    Unsolved,
}

/// Where winding steps have no room for nosing and riser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tight {
    /// Between the first front edge and the inner corner.
    First,
    /// Between the flights of a half turn.
    Gap,
}

/// What gives them the room.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Works {
    First(f64),
    Gap(f64),
    Nosing(f64),
}

fn tight_place(place: Tight, length: f64) -> String {
    match place {
        Tight::First => format!("the first flight, {length:.0} mm up to the inner corner,"),
        Tight::Gap => format!("the gap of {length:.0} mm between the flights"),
    }
}

fn taken(behind: f64, has_riser: bool) -> String {
    if has_riser {
        format!("nosing and riser, which take {behind:.0} mm together")
    } else {
        format!("a nosing of {behind:.0} mm")
    }
}

fn enough(works: Option<Works>, has_riser: bool) -> String {
    match works {
        Some(Works::First(length)) => format!("a first flight of {length:.0} mm is enough"),
        Some(Works::Gap(gap)) => format!("a gap of {gap:.0} mm is enough"),
        Some(Works::Nosing(nosing)) => format!("it works with a nosing of {nosing:.0} mm"),
        None if has_riser => "both together have to be less".to_owned(),
        None => "it has to be less".to_owned(),
    }
}

/// A measure that was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Measure {
    #[error("the height from floor to floor")]
    Height,
    #[error("the rise")]
    Rise,
    #[error("the going")]
    Going,
    #[error("the run")]
    Run,
    #[error("the width of the stair")]
    Width,
    #[error("the thickness or the width of the strings")]
    String,
    #[error("a margin of the strings")]
    Margin,
    #[error("the depth of the housings")]
    Housing,
    #[error("the wood that stays under the steps of cut strings")]
    Rest,
    #[error("the length by which treads reach beyond cut strings")]
    Overhang,
    #[error("the thickness of the treads")]
    Tread,
    #[error("the nosing")]
    Nosing,
    #[error("the thickness of the risers")]
    Riser,
    #[error("the depth of the grooves for the risers")]
    Groove,
    #[error("the rest of the exit tread on the floor")]
    ExitRest,
    #[error("the thickness of the posts")]
    Post,
    #[error("the height of the posts over the landing")]
    PostAbove,
    #[error("the section of the beams under the landing")]
    Beam,
    #[error("the gap between the flights")]
    Gap,
    #[error("a measure of the railing")]
    Railing,
    #[error("a limit for the steps")]
    Limits,
}

impl Measure {
    fn german(self) -> &'static str {
        match self {
            Self::Height => "Die Geschosshöhe",
            Self::Rise => "Die Steigung",
            Self::Going => "Der Auftritt",
            Self::Run => "Die Lauflänge",
            Self::Width => "Die Laufbreite",
            Self::String => "Die Dicke oder Breite der Wangen",
            Self::Margin => "Der Abstand der Stufen vom Rand der Wange",
            Self::Housing => "Die Einstemmtiefe",
            Self::Rest => "Das Holz, das unter den Stufen von der Wange bleibt,",
            Self::Overhang => "Der Überstand der Stufen über die Wangen",
            Self::Tread => "Die Dicke der Trittstufen",
            Self::Nosing => "Die Unterschneidung",
            Self::Riser => "Die Dicke der Setzstufen",
            Self::Groove => "Die Tiefe der Nuten für die Setzstufen",
            Self::ExitRest => "Das Auflager der Austrittsstufe",
            Self::Post => "Die Dicke der Pfosten",
            Self::PostAbove => "Die Höhe der Pfosten über dem Podest",
            Self::Beam => "Der Querschnitt der Podestbalken",
            Self::Gap => "Das Treppenauge",
            Self::Railing => "Eine Abmessung des Geländers",
            Self::Limits => "Ein Grenzwert für die Stufen",
        }
    }
}

/// A number without needless decimals, with a decimal comma.
pub(crate) fn plain(value: f64) -> String {
    if !value.is_finite() {
        return "keine Zahl".to_owned();
    }
    if value.fract() == 0.0 {
        return format!("{value:.0}");
    }
    let text = format!("{value:.2}").replace('.', ",");
    text.trim_end_matches('0').trim_end_matches(',').to_owned()
}

impl StairError {
    /// The same message in German, in a joiner's words.
    pub fn german(&self) -> String {
        match self {
            Self::NotFinite => "Eine Zahl ist unendlich oder keine Zahl.".to_owned(),
            Self::TooLarge => {
                "Eine Höhe oder Lage ist zu groß; erlaubt sind höchstens 10000000 mm (10 km) von null."
                    .to_owned()
            }
            Self::Direction => "Die Treppe braucht eine Richtung im Grundriss.".to_owned(),
            Self::Measure(measure) => format!(
                "{} ist nicht brauchbar: zu klein oder zu groß.",
                measure.german()
            ),
            Self::Outside {
                measure,
                value,
                low,
                high,
            } => {
                let (value, low, high) = (plain(*value), plain(*low), plain(*high));
                format!(
                    "{} ist {value} mm; erlaubt ist von {low} bis {high} mm.",
                    measure.german()
                )
            }
            Self::Count(_) => format!("Eine Treppe kann 2 bis {MAX_RISES} Steigungen haben."),
            Self::FewForLanding => {
                "Eine Treppe, die dreht, braucht mindestens 4 Steigungen.".to_owned()
            }
            Self::First { most } => {
                format!("Bis zum Podest können es 2 bis {most} Steigungen sein.")
            }
            Self::CutWinding => {
                "Gewendelte Stufen gibt es nur mit eingestemmten Wangen.".to_owned()
            }
            Self::ShortForWinding { needed } => format!(
                "Für die Wendelung ist die Treppe zu kurz: Die Lauflänge muss mindestens {needed:.0} mm sein."
            ),
            Self::WindingPlace { least, most } => format!(
                "Die Wendelung kann {least:.0} bis {most:.0} mm hinter der ersten Vorderkante beginnen."
            ),
            Self::LowRise { rise } => format!(
                "Bei {rise:.0} mm Steigung bleibt zwischen den Trittstufen kein Platz; es müssen weniger Stufen sein."
            ),
            Self::ShortGoing { going, least } => format!(
                "Ein Auftritt von {going:.0} mm lässt sich nicht bauen, nötig sind mindestens {least:.0} mm."
            ),
            Self::LowRail => {
                "Der Handlauf liegt zu tief: Zwischen ihm und dem Holz darunter bleibt kein Platz."
                    .to_owned()
            }
            Self::NarrowString { needed } => format!(
                "Die Wangen sind für diese Stufen zu schmal: Sie müssen {needed:.0} mm breit sein."
            ),
            Self::NoRoom {
                place,
                length,
                behind,
                has_riser,
                works,
            } => {
                let short = match place {
                    Tight::First => {
                        format!("Der erste Lauf ist mit {length:.0} mm bis zur Innenecke zu kurz")
                    }
                    Tight::Gap => format!("Ein Treppenauge von {length:.0} mm ist zu schmal"),
                };
                let taken = if *has_riser {
                    format!("Unterschneidung und Setzstufe, die zusammen {behind:.0} mm brauchen")
                } else {
                    format!("eine Unterschneidung von {behind:.0} mm")
                };
                let enough = match works {
                    Some(Works::First(length)) => format!("ein erster Lauf von {length:.0} mm reicht"),
                    Some(Works::Gap(gap)) => format!("ein Treppenauge von {gap:.0} mm reicht"),
                    Some(Works::Nosing(nosing)) => {
                        format!("mit einer Unterschneidung von {nosing:.0} mm geht es")
                    }
                    None if *has_riser => "beide zusammen müssen kleiner sein".to_owned(),
                    None => "sie muss kleiner sein".to_owned(),
                };
                format!("{short} für {taken}; {enough}.")
            }
            Self::Unsolved => "Mit diesen Werten lässt sich die Treppe nicht berechnen.".to_owned(),
        }
    }
}

/// A limit that a stair misses, or what is not as usual. It was built all the same.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    Rise {
        rise: f64,
        least: f64,
        most: f64,
    },
    Going {
        going: f64,
        least: f64,
    },
    /// Two rises and a going.
    Stride {
        stride: f64,
        least: f64,
        most: f64,
    },
    Width {
        width: f64,
        least: f64,
    },
    /// Of winding steps at the inner strings.
    Inner {
        going: f64,
        /// Beside the post in the corner, which has no limit, if it is less there.
        clear: Option<f64>,
        least: f64,
    },
    /// In a narrow corner the next riser begins where these end. They are lower by the depth of the groove, and
    /// the treads above them have none.
    Blunt {
        risers: Vec<u32>,
        lower: f64,
    },
    /// One flight has more rises than there should be without a landing.
    Flight {
        rises: u32,
        most: u32,
    },
}
