//! How lengths are written on a plan: in millimetres, or in metres and centimetres as on plans for buildings.

use crate::sheet::Language;
use crate::words::number;

const RAISED: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];

/// How lengths stand on a plan.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Figures {
    #[default]
    Millimetres,
    /// From 1 m up in metres with two decimals, below in centimetres; the millimetres that remain are a raised digit.
    Metres,
}

impl Figures {
    /// A length in mm as it stands on the plan.
    pub fn length(self, value: f64, language: Language) -> String {
        self.with_places(value, 1, language)
    }

    /// The same with so many decimals of a millimetre at most, where there are any.
    pub(crate) fn with_places(self, value: f64, places: usize, language: Language) -> String {
        match self {
            Self::Millimetres => number(value, places, language),
            Self::Metres if value.abs().round() >= 1000.0 => metres(value, language),
            Self::Metres => {
                let whole = value.abs().round();
                let centimetres = format!("{:.0}", (whole / 10.0).floor());
                signed(value, centimetres + &raised(whole))
            }
        }
    }
}

/// A length in mm in metres with two decimals, and the millimetres that remain as a raised digit.
pub fn metres(value: f64, language: Language) -> String {
    let whole = value.abs().round();
    let text = format!("{:.2}", (whole / 10.0).floor() / 100.0);
    let text = match language {
        Language::German => text.replace('.', ","),
        Language::English => text,
    };
    signed(value, text + &raised(whole))
}

fn signed(value: f64, text: String) -> String {
    if value.round() < 0.0 {
        format!("-{text}")
    } else {
        text
    }
}

/// The last digit of whole millimetres, raised; nothing for 0.
fn raised(whole: f64) -> String {
    let last = whole % 10.0;
    let digit = (1_u8..).zip(RAISED.iter().skip(1));
    let mut digit = digit.filter(|(own, _)| (f64::from(*own) - last).abs() < 0.5);
    digit.next().map(|(_, own)| *own).into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_of_a_building_are_in_metres_and_centimetres_with_raised_millimetres() {
        let cases = [
            (2135.0, "2,13⁵"),
            (885.0, "88⁵"),
            (1200.0, "1,20"),
            (900.0, "90"),
            (5.0, "0⁵"),
            (0.0, "0"),
            (-0.4, "0"),
            (-1250.0, "-1,25"),
            (-15.0, "-1⁵"),
            // The change from centimetres to metres goes by what is written.
            (999.4, "99⁹"),
            (999.6, "1,00"),
            (12_345.5, "12,34⁶"),
            (20_050.0, "20,05"),
            (1009.0, "1,00⁹"),
        ];
        for (value, wanted) in cases {
            let written = Figures::Metres.length(value, Language::German);
            assert_eq!(written, wanted, "{value}");
        }
        assert_eq!(metres(173.0, Language::English), "0.17³");
        assert_eq!(
            Figures::Millimetres.length(885.25, Language::German),
            "885,2"
        );
    }
}
