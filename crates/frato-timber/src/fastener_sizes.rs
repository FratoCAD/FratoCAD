//! Sizes of common fasteners, from public standards: hexagon heads ISO 4014, nuts ISO 4032, washers
//! for timber ISO 7094, hexagon head wood screws DIN 571, coarse pitch ISO 261, lengths ISO 888.

/// Head, nut and washer that go with a thread, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThreadSize {
    pub diameter: f64,
    pub pitch: f64,
    pub head_height: f64,
    /// Across the flats of head and nut.
    pub flats: f64,
    pub nut_height: f64,
    pub washer: WasherSize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WasherSize {
    pub diameter: f64,
    pub thickness: f64,
}

/// The head of a wood screw and the washer that fits below it, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrewSize {
    pub diameter: f64,
    pub head_height: f64,
    pub flats: f64,
    pub washer: WasherSize,
}

/// Thread, pitch, head, flats, nut, washer diameter and thickness.
const THREADS: [[f64; 7]; 6] = [
    [8.0, 1.25, 5.3, 13.0, 6.8, 28.0, 3.0],
    [10.0, 1.5, 6.4, 16.0, 8.4, 34.0, 3.0],
    [12.0, 1.75, 7.5, 18.0, 10.8, 44.0, 4.0],
    [16.0, 2.0, 10.0, 24.0, 14.8, 56.0, 5.0],
    [20.0, 2.5, 12.5, 30.0, 18.0, 72.0, 6.0],
    [24.0, 3.0, 15.0, 36.0, 21.5, 85.0, 6.0],
];

/// Diameter, head, flats, washer diameter and thickness.
const SCREWS: [[f64; 5]; 4] = [
    [6.0, 4.0, 10.0, 22.0, 2.0],
    [8.0, 5.5, 13.0, 28.0, 3.0],
    [10.0, 7.0, 17.0, 34.0, 3.0],
    [12.0, 8.0, 19.0, 44.0, 4.0],
];

/// For diameters outside the tables: at least three diameters wide and 0.3 thick, as EN 1995-1-1,
/// 10.4.3 asks for.
fn washer_by_rule(diameter: f64) -> WasherSize {
    WasherSize {
        diameter: 3.0 * diameter,
        thickness: 0.3 * diameter,
    }
}

impl ThreadSize {
    /// The usual size, or one in proportion for a thread that is not in the table.
    pub fn of(diameter: f64) -> Self {
        let known = THREADS.iter().find(|row| row[0] == diameter);
        match known {
            Some(
                &[
                    diameter,
                    pitch,
                    head_height,
                    flats,
                    nut_height,
                    across,
                    thickness,
                ],
            ) => Self {
                diameter,
                pitch,
                head_height,
                flats,
                nut_height,
                washer: WasherSize {
                    diameter: across,
                    thickness,
                },
            },
            None => Self {
                diameter,
                pitch: 0.125 * diameter,
                head_height: 0.65 * diameter,
                flats: 1.5 * diameter,
                nut_height: 0.9 * diameter,
                washer: washer_by_rule(diameter),
            },
        }
    }
}

impl ScrewSize {
    pub fn of(diameter: f64) -> Self {
        let known = SCREWS.iter().find(|row| row[0] == diameter);
        match known {
            Some(&[diameter, head_height, flats, across, thickness]) => Self {
                diameter,
                head_height,
                flats,
                washer: WasherSize {
                    diameter: across,
                    thickness,
                },
            },
            None => Self {
                diameter,
                head_height: 0.7 * diameter,
                flats: 1.6 * diameter,
                washer: washer_by_rule(diameter),
            },
        }
    }
}

/// The step from one usual length to the next: 5 mm up to 70, 10 mm up to 160, then 20 mm.
fn step(length: f64) -> (f64, f64) {
    if length < 70.0 {
        (0.0, 5.0)
    } else if length < 160.0 {
        (0.0, 10.0)
    } else {
        (160.0, 20.0)
    }
}

const SHORTEST: f64 = 20.0;
/// Rounding in the last digits must not cost a whole step.
const SLACK: f64 = 1e-6;

/// The smallest usual length that is not shorter.
pub fn usual_at_least(length: f64) -> f64 {
    let length = length - SLACK;
    let (base, step) = step(length);
    (base + ((length - base) / step).ceil() * step).max(SHORTEST)
}

/// The largest usual length that is not longer; whole millimetres if even the shortest is.
pub(crate) fn usual_at_most(length: f64) -> f64 {
    let length = length + SLACK;
    if length < SHORTEST {
        return length.floor().max(1.0);
    }
    let (base, step) = step(length);
    base + ((length - base) / step).floor() * step
}

/// Rod is cut from the bar in whole centimetres.
pub(crate) fn whole_centimetres(length: f64) -> f64 {
    ((length - SLACK) / 10.0).ceil() * 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_go_to_the_next_one_that_can_be_bought() {
        for (wanted, at_least, at_most) in [
            (12.0, 20.0, 12.0),
            (61.0, 65.0, 60.0),
            (70.0, 70.0, 70.0),
            (71.0, 80.0, 70.0),
            (152.0, 160.0, 150.0),
            (160.0 + 1e-9, 160.0, 160.0),
            (161.0, 180.0, 160.0),
            (226.8, 240.0, 220.0),
            (240.0 - 1e-9, 240.0, 240.0),
        ] {
            assert_eq!(usual_at_least(wanted), at_least, "{wanted}");
            assert_eq!(usual_at_most(wanted), at_most, "{wanted}");
        }
    }
}
