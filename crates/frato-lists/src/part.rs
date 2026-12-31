use frato_geom::{Cut, Shape};

use crate::error::{ListError, Result};

/// The cross section of a member, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Section {
    Rect {
        width: f64,
        height: f64,
    },
    Round {
        diameter: f64,
    },
    /// `width` is the extent across the length, `thickness` the depth of the plate.
    Panel {
        thickness: f64,
        width: f64,
    },
}

impl Section {
    /// Sort rank and the two dimensions, for ordering and grouping.
    pub(crate) fn key(&self) -> (u8, f64, f64) {
        match *self {
            Self::Rect { width, height } => (0, width, height),
            Self::Round { diameter } => (1, diameter, 0.0),
            Self::Panel { thickness, width } => (2, thickness, width),
        }
    }

    pub(crate) fn dims_valid(&self) -> bool {
        let (_, a, b) = self.key();
        a.is_finite() && a > 0.0 && b.is_finite() && (b > 0.0 || matches!(self, Self::Round { .. }))
    }
}

/// What the list needs to know about one element. The timber model fills it; the kernel supplies
/// the exact net volume.
#[derive(Debug, Clone, PartialEq)]
pub struct PartInput {
    pub id: u64,
    pub name: String,
    pub group: String,
    pub subgroup: String,
    pub material: String,
    pub comment: String,
    pub section: Section,
    /// The name of the profile of a steel beam, such as `HEB 160`; empty for timber. `section` is the box around it.
    pub profile: String,
    /// In millimetres. Lists, orders and cutting plans show it: there it is that of the finished part, with
    /// its tenons. Numbering compares it.
    pub length: f64,
    /// The blank in the element's local frame (X along the length, Y width, Z height).
    pub blank: Shape,
    /// The cuts in the same frame. Their order does not matter.
    pub cuts: Vec<Cut>,
    /// Exact volume after all cuts, in mm3, from the kernel.
    pub net_volume: Option<f64>,
    /// The number the element carries already.
    pub part_number: Option<u32>,
}

impl PartInput {
    /// Whether its section, length and volume are sizes that a part can have.
    pub fn validate(&self) -> Result<()> {
        let bad = |what| Err(ListError::BadValue { id: self.id, what });
        if !self.section.dims_valid() {
            return bad("section");
        }
        if !(self.length.is_finite() && self.length > 0.0) {
            return bad("length");
        }
        if let Some(volume) = self.net_volume
            && !(volume.is_finite() && volume >= 0.0)
        {
            return bad("net volume");
        }
        Ok(())
    }

    /// What it is made of, as a list says it: the material, and behind it the profile of a steel beam. So every profile
    /// has rows, sums and bars of its own.
    pub(crate) fn stuff(&self) -> String {
        match (self.material.trim(), self.profile.as_str()) {
            (_, "") => self.material.clone(),
            ("", profile) => profile.to_owned(),
            (material, profile) => format!("{material}, {profile}"),
        }
    }

    /// Volume of the blank alone, in mm3. That of a body from another program is its raw timber, also if it is only
    /// a surface.
    pub fn gross_volume(&self) -> f64 {
        match (&self.blank, self.section) {
            // The timber a body from another program is cut from can be longer than the body.
            (Shape::Body { .. }, Section::Round { diameter }) => {
                std::f64::consts::FRAC_PI_4 * diameter * diameter * self.length
            }
            (Shape::Body { .. }, Section::Rect { width, height }) => width * height * self.length,
            (blank, _) => blank.volume(),
        }
    }
}

/// Face in m² and solid in m³ per infill material. Fields are prisms, including those beside braces.
/// Never report a partial sum when one solid could not be measured.
pub fn infill_amounts(
    parts: impl Iterator<Item = PartInput>,
) -> Option<std::collections::BTreeMap<String, (f64, f64)>> {
    let mut amounts = std::collections::BTreeMap::new();
    for part in parts {
        let Section::Panel { thickness, .. } = part.section else {
            return None;
        };
        let volume = part.net_volume?;
        let (face, solid) = amounts.entry(part.material).or_insert((0., 0.));
        *face += volume / thickness / 1e6;
        *solid += volume / 1e9;
    }
    Some(amounts)
}
