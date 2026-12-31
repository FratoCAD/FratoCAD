//! Units of the numbers in a file, and the check that the plan has a believable size in them.

use crate::Note;

/// A unit of length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Millimetre,
    Centimetre,
    Decimetre,
    Metre,
    Kilometre,
    Inch,
    Foot,
    Yard,
    Mile,
    /// 1/1000 inch.
    Mil,
    /// US survey foot, 1200/3937 m.
    SurveyFoot,
}

impl Unit {
    /// The units the user may choose from, in the order of a list.
    pub const ALL: [Unit; 11] = [
        Unit::Millimetre,
        Unit::Centimetre,
        Unit::Decimetre,
        Unit::Metre,
        Unit::Kilometre,
        Unit::Inch,
        Unit::Foot,
        Unit::Yard,
        Unit::Mile,
        Unit::Mil,
        Unit::SurveyFoot,
    ];

    /// Millimetres in one unit.
    pub fn millimetres(self) -> f64 {
        match self {
            Unit::Millimetre => 1.0,
            Unit::Centimetre => 10.0,
            Unit::Decimetre => 100.0,
            Unit::Metre => 1000.0,
            Unit::Kilometre => 1_000_000.0,
            Unit::Inch => 25.4,
            Unit::Foot => 304.8,
            Unit::Yard => 914.4,
            Unit::Mile => 1_609_344.0,
            Unit::Mil => 0.0254,
            Unit::SurveyFoot => 304.800_609_601_219_2,
        }
    }

    /// From `$INSUNITS`. Zero (unitless) and units of no use for buildings (angstrom,
    /// light year and the like) give `None`.
    pub fn from_insunits(code: i64) -> Option<Self> {
        Some(match code {
            1 | 22 => Unit::Inch,
            2 => Unit::Foot,
            3 | 24 => Unit::Mile,
            4 => Unit::Millimetre,
            5 => Unit::Centimetre,
            6 => Unit::Metre,
            7 => Unit::Kilometre,
            9 => Unit::Mil,
            10 | 23 => Unit::Yard,
            14 => Unit::Decimetre,
            21 => Unit::SurveyFoot,
            _ => return None,
        })
    }

    pub fn name_en(self) -> &'static str {
        match self {
            Unit::Millimetre => "millimetres",
            Unit::Centimetre => "centimetres",
            Unit::Decimetre => "decimetres",
            Unit::Metre => "metres",
            Unit::Kilometre => "kilometres",
            Unit::Inch => "inches",
            Unit::Foot => "feet",
            Unit::Yard => "yards",
            Unit::Mile => "miles",
            Unit::Mil => "mils (1/1000 inch)",
            Unit::SurveyFoot => "US survey feet",
        }
    }

    pub fn name_de(self) -> &'static str {
        match self {
            Unit::Millimetre => "Millimeter",
            Unit::Centimetre => "Zentimeter",
            Unit::Decimetre => "Dezimeter",
            Unit::Metre => "Meter",
            Unit::Kilometre => "Kilometer",
            Unit::Inch => "Zoll",
            Unit::Foot => "Fuß",
            Unit::Yard => "Yard",
            Unit::Mile => "Meilen",
            Unit::Mil => "Mil (1/1000 Zoll)",
            Unit::SurveyFoot => "US-Vermessungsfuß",
        }
    }
}

/// Where the unit that was used comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitBasis {
    /// The file declares it and the plan size is believable in it.
    Declared,
    /// The file declares nothing, or something unbelievable; chosen from the plan size.
    Guessed,
    /// The caller decided.
    Chosen,
}

/// What is known about the unit, for the dialog of the command.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitReport {
    /// `$INSUNITS` of the file, if it names a unit we know.
    pub declared: Option<Unit>,
    /// `$MEASUREMENT`: false for English (inch based) drawings, true for metric, `None` if absent.
    pub metric: Option<bool>,
    /// What we propose for this file.
    pub proposed: Unit,
    /// What was used to make the millimetre values (the proposal unless the caller chose).
    pub used: Unit,
    pub basis: UnitBasis,
    /// The larger side of the plan in drawing units, without stray elements; `None` for an empty
    /// drawing.
    pub extent_units: Option<f64>,
    /// The same in millimetres with the unit that was used.
    pub extent_mm: Option<f64>,
    /// Said when the declared unit was not believed, the unit had to be guessed, or the chosen
    /// unit makes the plan unbelievably big or small.
    pub warning: Option<Note>,
}

/// A plan or section smaller than this in millimetres, or larger than the second, is not believed
/// when a unit is declared (a connection detail is 30 mm at least, a site 1 km at most).
const BELIEVABLE_MM: (f64, f64) = (30.0, 1_000_000.0);
/// The size of a building plan; the first guess looks for a unit that lands in here.
const TYPICAL_MM: (f64, f64) = (3_000.0, 150_000.0);
const WIDE_MM: (f64, f64) = (100.0, 1_000_000.0);

fn within(v: f64, range: (f64, f64)) -> bool {
    v >= range.0 && v <= range.1
}

/// Proposes the unit from what the file declares and the larger side of the plan in drawing units.
/// Pure, so that it can be tested with a table.
pub fn propose_unit(
    declared: Option<Unit>,
    metric: Option<bool>,
    extent_units: Option<f64>,
) -> (Unit, UnitBasis) {
    let Some(w) = extent_units.filter(|w| *w > 0.0) else {
        return (declared.unwrap_or(Unit::Millimetre), UnitBasis::Declared);
    };
    if let Some(d) = declared
        && within(w * d.millimetres(), BELIEVABLE_MM)
    {
        return (d, UnitBasis::Declared);
    }
    let order: &[Unit] = if metric == Some(false) {
        &[
            Unit::Inch,
            Unit::Foot,
            Unit::Millimetre,
            Unit::Centimetre,
            Unit::Metre,
        ]
    } else {
        &[Unit::Millimetre, Unit::Centimetre, Unit::Metre]
    };
    for range in [TYPICAL_MM, WIDE_MM] {
        if let Some(u) = order
            .iter()
            .copied()
            .find(|u| within(w * u.millimetres(), range))
        {
            return (u, UnitBasis::Guessed);
        }
    }
    (declared.unwrap_or(Unit::Millimetre), UnitBasis::Declared)
}

pub(crate) fn describe_mm(mm: f64) -> (String, String) {
    if mm >= 1000.0 {
        let m = mm / 1000.0;
        (
            format!("{m:.1} m"),
            format!("{} m", format!("{m:.1}").replace('.', ",")),
        )
    } else {
        (format!("{mm:.0} mm"), format!("{mm:.0} mm"))
    }
}

pub(crate) fn report(
    declared: Option<Unit>,
    metric: Option<bool>,
    extent_units: Option<f64>,
    choice: crate::UnitChoice,
) -> UnitReport {
    let (proposed, proposed_basis) = propose_unit(declared, metric, extent_units);
    let (used, basis) = match choice {
        crate::UnitChoice::Auto => (proposed, proposed_basis),
        crate::UnitChoice::Fixed(u) => (u, UnitBasis::Chosen),
    };
    let extent_mm = extent_units.map(|w| w * used.millimetres());
    let mut warning = None;
    if let Some(mm) = extent_mm {
        let (en_size, de_size) = describe_mm(mm);
        if basis == UnitBasis::Guessed {
            warning = Some(match declared {
                Some(d) => {
                    let (en_was, de_was) =
                        describe_mm(extent_units.unwrap_or(0.0) * d.millimetres());
                    Note::new(
                        format!(
                            "The file says {} but the plan would then be {en_was} wide. Assumed {} instead ({en_size} wide).",
                            d.name_en(),
                            used.name_en()
                        ),
                        format!(
                            "Die Datei nennt {}, dann wäre der Plan aber {de_was} breit. Stattdessen angenommen: {} ({de_size} breit).",
                            d.name_de(),
                            used.name_de()
                        ),
                    )
                }
                None => Note::new(
                    format!(
                        "The file does not say its unit. Assumed {} because the plan is then {en_size} wide.",
                        used.name_en()
                    ),
                    format!(
                        "Die Datei nennt keine Einheit. Angenommen: {}, dann ist der Plan {de_size} breit.",
                        used.name_de()
                    ),
                ),
            });
        } else if !within(mm, BELIEVABLE_MM) {
            warning = Some(Note::new(
                format!(
                    "With {} the plan is {en_size} wide, which is unusual.",
                    used.name_en()
                ),
                format!(
                    "Mit {} ist der Plan {de_size} breit, das ist ungewöhnlich.",
                    used.name_de()
                ),
            ));
        }
    }
    UnitReport {
        declared,
        metric,
        proposed,
        used,
        basis,
        extent_units,
        extent_mm,
        warning,
    }
}
