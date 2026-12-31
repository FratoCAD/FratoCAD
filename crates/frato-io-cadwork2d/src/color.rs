use frato_io_dxf::Color;

/// The colours by number that are known: from the solids of cadwork 3D files, which carry the
/// number and the colour side by side, and from the preview picture of a 2D plan.
const KNOWN: [(i32, [u8; 3]); 28] = [
    (1, [0, 255, 255]),
    (2, [0, 130, 255]),
    (3, [0, 255, 0]),
    (4, [153, 153, 153]),
    (5, [255, 0, 0]),
    (6, [168, 115, 0]),
    (7, [255, 255, 0]),
    (8, [255, 255, 255]),
    (9, [0, 168, 81]),
    (10, [255, 168, 0]),
    (11, [168, 0, 255]),
    (12, [180, 30, 30]),
    (15, [77, 77, 77]),
    (18, [233, 233, 233]),
    (29, [0, 214, 255]),
    (42, [230, 153, 0]),
    (56, [0, 0, 230]),
    (65, [205, 96, 0]),
    (80, [0, 0, 205]),
    (85, [205, 0, 173]),
    (88, [168, 0, 0]),
    (90, [178, 178, 178]),
    (121, [0, 126, 65]),
    (220, [115, 168, 168]),
    (232, [126, 89, 89]),
    (233, [126, 99, 89]),
    (237, [117, 126, 89]),
    (254, [126, 89, 109]),
];

/// The number of a colour that stands beside it by its value.
const OWN_VALUE: i32 = 996;

/// The colour of an element as the file gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Paint {
    pub(crate) number: i32,
    /// Red in the lowest byte, then green and blue; only of use with [`OWN_VALUE`].
    pub(crate) value: i32,
}

impl Paint {
    pub(crate) fn number(number: impl Into<i32>) -> Self {
        Self {
            number: number.into(),
            value: 0,
        }
    }

    /// The colour; 0 and 999 are "no colour of its own". `None` for a number that is not known.
    pub(crate) fn color(self) -> Option<Color> {
        if self.number == OWN_VALUE {
            let [r, g, b, _] = self.value.to_le_bytes();
            return Some(Color::rgb(r, g, b));
        }
        if self.is_none() {
            return Some(Color::WHITE);
        }
        KNOWN
            .iter()
            .find(|(known, _)| *known == self.number)
            .map(|&(_, [r, g, b])| Color::rgb(r, g, b))
    }

    pub(crate) fn is_none(self) -> bool {
        matches!(self.number, 0 | 999)
    }
}
