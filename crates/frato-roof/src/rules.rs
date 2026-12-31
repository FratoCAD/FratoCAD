//! What timbers a roof gets. The defaults are a carpenter's first choice, not a proof of strength.

use serde::{Deserialize, Serialize};

use crate::error::{Measure, Result, RoofError};

/// More timbers than this are refused.
pub const MAX_MEMBERS: usize = 5_000;
const MAX_MEASURE: f64 = 1.0e5;
const MAX_PURLINS: usize = 8;

/// A rectangular section: `width` lies level, `height` stands on it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub width: f64,
    pub height: f64,
}

/// A section of which somebody gave one measure, both or none. What was not given is that of something else.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct OwnSection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
}

impl OwnSection {
    pub fn is_empty(&self) -> bool {
        self.width.is_none() && self.height.is_none()
    }

    /// The whole section, with the measures of `other` where none was given.
    #[must_use]
    pub fn or(self, other: Section) -> Section {
        Section {
            width: self.width.unwrap_or(other.width),
            height: self.height.unwrap_or(other.height),
        }
    }
}

/// Distances between the middles of the rafters ("Sprungmaß").
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spacing {
    /// Equal gaps, as wide as possible up to `largest`, between the rafters that have their fixed
    /// place: those at the verges and those at the ends of a hipped ridge.
    Even { largest: f64 },
    /// Always `distance`, counted from one end; the last gap before a verge is smaller.
    Fixed { distance: f64, from: StartEdge },
}

/// The end of the eaves the rafters are counted from, as seen from outside, standing in front of the
/// side with the lowest number that belongs to a ridge. The surface behind the ridge is counted from
/// the same end of the house, so that its rafters stand opposite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartEdge {
    Left,
    Right,
}

/// Where a middle purlin lies on every surface it can reach.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PurlinPlace {
    /// The height of its top.
    Top(f64),
    /// The share of the way from the wall plate (0) to the highest point of the side (1).
    Share(f64),
}

/// What lies under or between the rafters at a level ridge.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RidgeTimber {
    /// The rafters lean against each other.
    None,
    /// A purlin under them.
    Purlin(Section),
    /// A plank between them.
    Board(Section),
}

/// How the lower end of the rafters is cut.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EavesCut {
    Plumb,
    /// At right angles to the rafter.
    Square,
    Level,
    /// Plumb over `face`, below that level.
    PlumbLevel {
        face: f64,
    },
}

/// Underside of the tie, in world coordinates or following both purlins.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TieHeight {
    Purlin,
    #[serde(untagged)]
    Fixed(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TieJoint {
    None,
    Screws,
    Tenon,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TieKind {
    Between {
        every: usize,
        joint: TieJoint,
    },
    Pair {
        every: usize,
        setback: f64,
        bolts: usize,
        diameter: f64,
    },
}

impl TieKind {
    pub fn every(self) -> usize {
        match self {
            Self::Between { every, .. } | Self::Pair { every, .. } => every,
        }
    }
}

/// Keep old drawings on the original placement rule until a new option is used.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum TieLayout {
    New(TieKind),
    Legacy {},
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CollarTies {
    pub section: Section,
    pub height: TieHeight,
    #[serde(flatten)]
    pub layout: TieLayout,
}

impl CollarTies {
    pub fn is_new(self) -> bool {
        matches!(self.layout, TieLayout::New(_)) || self.height == TieHeight::Purlin
    }
}

/// What holds the ends at openings, including dormers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrimmerJoint {
    None,
    Tenon,
    Screws,
    Hanger,
}

/// The rules the timbers are made by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FramingRules {
    pub rafter: Section,
    pub spacing: Spacing,
    /// How deep the birdsmouth goes into the rafter, measured square to its underside. Over a purlin
    /// so narrow that the seat would be longer than it is wide, it is made less deep.
    pub birdsmouth: f64,
    pub eaves_cut: EavesCut,
    /// The purlin on the wall, its outer face in line with the side of the outline.
    pub plate: Option<Section>,
    pub middle_purlins: Vec<PurlinPlace>,
    /// The section of middle purlins and of the purlin under a break.
    pub purlin: Section,
    pub ridge: RidgeTimber,
    pub hip: Section,
    pub valley: Section,
    /// True: the hip rafter reaches up to the hip and is bevelled on both sides. False: it lies lower,
    /// so that its upper edges touch the surfaces, and stays square.
    pub backed_hips: bool,
    pub collar_ties: Option<CollarTies>,
    /// Two rafters side by side at each side of an opening.
    pub double_trimmers: bool,
    /// Absent in older drawings, where only the end cuts were made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trimmer_joint: Option<TrimmerJoint>,
    /// Two headers side by side above and below an opening.
    pub double_headers: bool,
    /// Rafters shorter than this are left out.
    pub shortest: f64,
}

impl Default for FramingRules {
    fn default() -> Self {
        let section = |width, height| Section { width, height };
        Self {
            rafter: section(80.0, 200.0),
            spacing: Spacing::Even { largest: 800.0 },
            birdsmouth: 40.0,
            eaves_cut: EavesCut::Plumb,
            plate: Some(section(120.0, 120.0)),
            middle_purlins: Vec::new(),
            purlin: section(140.0, 240.0),
            ridge: RidgeTimber::Purlin(section(140.0, 240.0)),
            hip: section(120.0, 240.0),
            // As deep as the plumb cuts of the jack rafters up to 38 degrees. A deeper one would run into
            // the cladding of the walls at the inner corner.
            valley: section(120.0, 220.0),
            backed_hips: true,
            collar_ties: None,
            double_trimmers: false,
            trimmer_joint: None,
            double_headers: false,
            shortest: 300.0,
        }
    }
}

impl FramingRules {
    /// Whether every rafter needs the one opposite: without a timber under the ridge each holds the other, and a
    /// collar tie has one at each end.
    pub fn has_pairs(&self) -> bool {
        self.ridge == RidgeTimber::None || self.collar_ties.is_some()
    }

    /// The depth of the birdsmouth over a purlin of this width: the seat is never longer than the
    /// purlin is wide.
    pub fn birdsmouth_on(&self, purlin_width: f64, pitch: f64) -> f64 {
        self.birdsmouth.min(purlin_width * pitch.sin())
    }

    /// The depth of the rafter above the birdsmouth on the wall plate ("Obholz"), for
    /// [`crate::eaves_height`].
    pub fn above_plate(&self, pitch: f64) -> f64 {
        let width = self.plate.map_or(f64::MAX, |plate| plate.width);
        self.rafter.height - self.birdsmouth_on(width, pitch)
    }

    pub(crate) fn check(&self) -> Result<()> {
        let measure = |value: f64, what: Measure| {
            if value.is_finite() && value > 0.0 && value <= MAX_MEASURE {
                Ok(())
            } else {
                Err(RoofError::Outside {
                    measure: what,
                    value,
                    low: 0.0,
                    high: MAX_MEASURE,
                })
            }
        };
        // The next two are no range of their own: what is left after the other measure.
        let left = |value: f64, what: Measure| {
            if value > 0.0 && value.is_finite() {
                Ok(())
            } else {
                Err(RoofError::Measure(what))
            }
        };
        let mut sections = vec![self.rafter, self.purlin, self.hip, self.valley];
        sections.extend(self.plate);
        sections.extend(self.collar_ties.map(|ties| ties.section));
        if let RidgeTimber::Purlin(section) | RidgeTimber::Board(section) = self.ridge {
            sections.push(section);
        }
        for section in sections {
            measure(section.width, Measure::Section)?;
            measure(section.height, Measure::Section)?;
        }
        let (Spacing::Even { largest: distance } | Spacing::Fixed { distance, .. }) = self.spacing;
        measure(distance, Measure::Spacing)?;
        // Two rafters side by side are the closest that makes sense.
        left(distance - self.rafter.width + 1e-9, Measure::Spacing)?;
        measure(self.birdsmouth, Measure::Birdsmouth)?;
        left(self.rafter.height - self.birdsmouth, Measure::Birdsmouth)?;
        if self.middle_purlins.len() > MAX_PURLINS {
            return Err(RoofError::Measure(Measure::PurlinPlace));
        }
        for place in &self.middle_purlins {
            let fine = match place {
                PurlinPlace::Top(height) => height.abs() <= 10.0 * MAX_MEASURE,
                PurlinPlace::Share(share) => (0.0..=1.0).contains(share),
            };
            if !fine {
                return Err(RoofError::Measure(Measure::PurlinPlace));
            }
        }
        if let EavesCut::PlumbLevel { face } = self.eaves_cut {
            measure(face, Measure::EavesFace)?;
        }
        if let Some(ties) = self.collar_ties {
            let height = match ties.height {
                TieHeight::Fixed(z) => z.abs(),
                TieHeight::Purlin
                    if self.middle_purlins.is_empty()
                        || matches!(ties.layout, TieLayout::Legacy {}) =>
                {
                    return Err(RoofError::TieSupport);
                }
                TieHeight::Purlin => 0.0,
            };
            if let TieLayout::New(kind) = ties.layout {
                if kind.every() == 0 {
                    return Err(RoofError::TieSettings);
                }
                if let TieKind::Pair {
                    setback,
                    bolts,
                    diameter,
                    ..
                } = kind
                    && (!(0.0..self.rafter.height / 2.0).contains(&setback)
                        || bolts > 2
                        || !(diameter > 0.0 && diameter <= 1000.0))
                {
                    return Err(RoofError::TieSettings);
                }
            }
            if height.is_nan() || height > 10.0 * MAX_MEASURE {
                return Err(RoofError::Measure(Measure::CollarHeight));
            }
        }
        if !self.shortest.is_finite() {
            return Err(RoofError::NotFinite);
        }
        Ok(())
    }
}
