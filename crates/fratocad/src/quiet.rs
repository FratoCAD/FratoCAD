//! The colours of "bodies in colour" for parts that have none of their own. The colours of the list of
//! materials are those of nature, and most woods look alike in them; without grain that says little. Here each
//! kind of material has a quiet colour that can be told from the others. A colour that somebody wrote into the
//! list of materials stays.

use std::sync::OnceLock;

use frato_session::Materials;

/// Materials of the shipped list and what stands for them. Those that share a colour in the list share this one.
/// The last three are names that no list knows, one for each tone they can get.
const COLOURS: [(&str, [f32; 3]); 21] = [
    ("C24", [0.85, 0.74, 0.48]),
    ("GL24h", [0.87, 0.61, 0.45]),
    ("Douglasie", [0.78, 0.51, 0.47]),
    ("Eiche", [0.55, 0.45, 0.38]),
    ("Schalung", [0.72, 0.73, 0.46]),
    ("Sperrholz", [0.80, 0.60, 0.67]),
    ("OSB/3", [0.57, 0.68, 0.46]),
    ("Holzfaserplatte", [0.62, 0.54, 0.71]),
    ("Gipskartonplatte", [0.79, 0.84, 0.91]),
    ("Beton", [0.58, 0.61, 0.64]),
    ("Mineralwolle", [0.94, 0.90, 0.60]),
    ("EPS 035", [0.80, 0.91, 0.84]),
    ("Lehmputz", [0.69, 0.50, 0.34]),
    ("Dachziegel", [0.72, 0.38, 0.33]),
    ("Stahl S235", [0.46, 0.58, 0.73]),
    ("Floatglas", [0.48, 0.76, 0.80]),
    ("PE-Folie sd 100 m", [0.60, 0.77, 0.70]),
    ("Bitumenbahn", [0.35, 0.35, 0.42]),
    ("a", [0.76, 0.66, 0.56]),
    ("b", [0.66, 0.71, 0.63]),
    ("c", [0.72, 0.63, 0.63]),
];

/// The quiet colour for that of a material. None for a colour that the shipped list does not have.
pub fn of(colour: [f32; 3]) -> Option<[f32; 3]> {
    static PAIRS: OnceLock<Vec<([f32; 3], [f32; 3])>> = OnceLock::new();
    let pairs = PAIRS.get_or_init(|| {
        let shipped = Materials::default();
        let pair = |(name, quiet): &(&str, [f32; 3])| (shipped.look(name).colour, *quiet);
        COLOURS.iter().map(pair).collect()
    });
    // Colours are kept in whole steps of 255.
    let is_same = |other: &[f32; 3]| other.iter().zip(colour).all(|(a, b)| (a - b).abs() < 0.003);
    let mut pairs = pairs.iter();
    pairs.find(|(own, _)| is_same(own)).map(|(_, quiet)| *quiet)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Bodies in colour" must not look like "bodies with material", and no two materials alike.
    #[test]
    fn every_shipped_colour_has_a_quiet_one_that_can_be_told_from_all_others() {
        let shipped = Materials::default();
        let far = |a: [f32; 3], b: [f32; 3]| {
            let parts = a.iter().zip(b).map(|(a, b)| (a - b).abs());
            parts.fold(0.0, f32::max)
        };
        let quiet: Vec<[f32; 3]> = COLOURS
            .iter()
            .filter_map(|(name, _)| of(shipped.look(name).colour))
            .collect();
        assert_eq!(quiet.len(), COLOURS.len());
        for (index, one) in quiet.iter().enumerate() {
            for other in quiet.iter().skip(index + 1) {
                assert!(far(*one, *other) > 0.05, "{one:?} {other:?}");
            }
        }
        for name in ["C24", "GL24h", "OSB/3", "Gipskartonplatte", "Stahl S235"] {
            let own = shipped.look(name).colour;
            assert!(
                of(own).is_some_and(|quiet| far(own, quiet) > 0.05),
                "{name}"
            );
        }
        // Somebody wrote this one into the list.
        assert_eq!(of([0.1, 0.9, 0.2]), None);
    }
}
