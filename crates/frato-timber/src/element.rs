use std::collections::BTreeMap;
use std::fmt;

use frato_geom::{Aabb, DVec3, Frame, GeomError, OutlineWork, Region};
use serde::{Deserialize, Serialize};

use crate::body::Body;
use crate::error::{Result, bounded, positive_bounded};
use crate::geometry::{Beam, blank_corners};
use crate::steel_profile::SteelProfile;

/// No section side, length or outline coordinate may exceed this, in millimetres.
pub const MAX_DIMENSION: f64 = 1.0e7;
/// No position coordinate may exceed this, in millimetres.
pub const MAX_COORDINATE: f64 = 1.0e9;

/// The id of an element. Numbers are never reused within one model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ElementId(pub u64);

/// As messages write it and the command line reads it: `#8`.
impl fmt::Display for ElementId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

impl ElementId {
    /// `E8`, for file names and for files of other programs, where a `#` could mean something else.
    pub fn code(self) -> String {
        format!("E{}", self.0)
    }

    /// `#8 Rafter`, or `#8` if the element has no name. For messages: a name that fills a page is cut.
    pub fn with_name(self, name: &str) -> String {
        const LONGEST: usize = 400;
        let name = name.trim();
        match name.char_indices().nth(LONGEST) {
            _ if name.is_empty() => self.to_string(),
            Some((end, _)) => format!("{self} {}…", name.get(..end).unwrap_or_default()),
            None => format!("{self} {name}"),
        }
    }
}

/// The cross-section of a beam or of the timber a body is cut from. Decision: the local Y axis runs across `width`, Z across `height`;
/// a round section is `diameter` wide and high, with its centre at (diameter/2, diameter/2).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    Rect { width: f64, height: f64 },
    Round { diameter: f64 },
}

impl Section {
    /// The extent along local Y.
    pub fn width(&self) -> f64 {
        match *self {
            Self::Rect { width, .. } => width,
            Self::Round { diameter } => diameter,
        }
    }

    /// The extent along local Z.
    pub fn height(&self) -> f64 {
        match *self {
            Self::Rect { height, .. } => height,
            Self::Round { diameter } => diameter,
        }
    }

    pub fn area(&self) -> f64 {
        match *self {
            Self::Rect { width, height } => width * height,
            Self::Round { diameter } => std::f64::consts::PI * diameter * diameter / 4.0,
        }
    }

    pub(crate) fn validate(&self) -> Result<()> {
        match *self {
            Self::Rect { width, height } => {
                positive_bounded(width, MAX_DIMENSION, "section width")?;
                positive_bounded(height, MAX_DIMENSION, "section height")?;
            }
            Self::Round { diameter } => {
                positive_bounded(diameter, MAX_DIMENSION, "section diameter")?;
            }
        }
        Ok(())
    }
}

/// What an element is. The local frame has its origin at the start reference corner, X along the
/// length, Y across the width, Z up the height. A panel's outline lies in local XY and its
/// thickness grows along local Z. A body is whatever another program made of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Beam { section: Section, length: f64 },
    Panel { outline: Region, thickness: f64 },
    Body(Body),
}

/// Decision: all text fields may be empty; user attributes are sorted by key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attributes {
    pub name: String,
    pub group: String,
    pub subgroup: String,
    /// The name of the storey it is in, such as `EG`; empty if none is known. It carries no height.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub storey: String,
    pub material: String,
    /// The colour it is shown in; without one its name or its material decides. In a file `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "colour_text")]
    pub colour: Option<[u8; 3]>,
    pub comment: String,
    pub user: BTreeMap<String, String>,
}

/// A colour in a file. What is none, whatever its type, does not make the file unreadable: the part has no
/// colour then.
mod colour_text {
    use serde::{Deserialize, Deserializer, Serializer, de::IgnoredAny};

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Text(String),
        Other(IgnoredAny),
    }

    pub fn serialize<S: Serializer>(
        colour: &Option<[u8; 3]>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match colour {
            Some([r, g, b]) => serializer.serialize_str(&format!("#{r:02x}{g:02x}{b:02x}")),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<[u8; 3]>, D::Error> {
        Ok(match Stored::deserialize(deserializer)? {
            Stored::Text(text) => read(&text),
            Stored::Other(_) => None,
        })
    }

    fn read(text: &str) -> Option<[u8; 3]> {
        let digits = text.strip_prefix('#')?;
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
        Some([r, g, b])
    }
}

/// Decision: auxiliary elements take part in joints but are left out of production lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Production,
    Auxiliary,
}

/// A beam, a panel or a body with its place in the world. The joints that touch it live in the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub frame: Frame,
    pub kind: Kind,
    pub attributes: Attributes,
    pub role: Role,
    /// Whether it comes ready made, like the frame of a window. Such a part is auxiliary, but it is there in
    /// the building: it is drawn, weighed and exported.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_bought: bool,
    /// A continuous building course, also after detaching it from its recipe.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_solid: bool,
    /// Whether somebody said by hand what it counts as. That goes before a rule for its name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_role_given: bool,
    /// Decision: stored for the command layer, which uses it to choose between host and guest; a
    /// joint always names its roles itself, so evaluation never reads this number.
    pub cut_priority: i32,
    /// Of a body, typed for energy advice, W/(m²K).
    #[serde(
        default,
        deserialize_with = "frato_geom::or_unfit",
        skip_serializing_if = "Option::is_none"
    )]
    pub u_value: Option<f64>,
    /// Of a body, typed for energy advice, kg/m².
    #[serde(
        default,
        deserialize_with = "frato_geom::or_unfit",
        skip_serializing_if = "Option::is_none"
    )]
    pub mass: Option<f64>,
}

impl Element {
    pub fn beam(frame: Frame, section: Section, length: f64) -> Result<Self> {
        let element = Self::with_kind(frame, Kind::Beam { section, length });
        element.validate()?;
        Ok(element)
    }

    pub fn panel(frame: Frame, outline: Region, thickness: f64) -> Result<Self> {
        let element = Self::with_kind(frame, Kind::Panel { outline, thickness });
        element.validate()?;
        Ok(element)
    }

    pub fn body(frame: Frame, body: Body) -> Result<Self> {
        let element = Self::with_kind(frame, Kind::Body(body));
        element.validate()?;
        Ok(element)
    }

    fn with_kind(frame: Frame, kind: Kind) -> Self {
        Self {
            frame,
            kind,
            attributes: Attributes::default(),
            role: Role::Production,
            is_bought: false,
            is_solid: false,
            is_role_given: false,
            cut_priority: 0,
            u_value: None,
            mass: None,
        }
    }

    /// The box in the world around the element as it is modelled, before joints lengthen or cut it.
    pub fn bounds(&self) -> Option<Aabb> {
        let corners = self.corners().into_iter();
        Aabb::around(corners.map(|c| self.frame.point_to_world(c)))
    }

    /// The same box in its own frame.
    pub fn own_bounds(&self) -> Option<Aabb> {
        Aabb::around(self.corners())
    }

    fn corners(&self) -> Vec<DVec3> {
        let length = Beam::of(self).map_or(0.0, |beam| beam.length);
        blank_corners(self, (0.0, length))
    }

    /// Of a beam or a body along its X axis; a panel has none.
    pub fn length(&self) -> f64 {
        match &self.kind {
            Kind::Beam { length, .. } | Kind::Body(Body { length, .. }) => *length,
            Kind::Panel { .. } => 0.0,
        }
    }

    /// That of a steel beam.
    pub fn profile(&self) -> Option<SteelProfile> {
        match &self.kind {
            Kind::Body(body) => body.profile,
            Kind::Beam { .. } | Kind::Panel { .. } => None,
        }
    }

    /// Whether it can get another length: a timber or a beam of steel.
    pub fn has_free_length(&self) -> bool {
        match &self.kind {
            Kind::Beam { .. } => true,
            Kind::Body(_) => self.profile().is_some(),
            Kind::Panel { .. } => false,
        }
    }

    /// Gives it another length at its end. What has no free length stays as it is. One of nothing or less is taken,
    /// for whoever asks to refuse it with better words.
    pub fn set_length(&mut self, to: f64) -> Result<()> {
        match &mut self.kind {
            Kind::Beam { length, .. } => *length = to,
            Kind::Body(body) => match body.profile {
                Some(profile) if to > 0.0 => *body = profile.body(to)?,
                Some(_) => body.length = to,
                None => {}
            },
            Kind::Panel { .. } => {}
        }
        Ok(())
    }

    /// The section of a beam or a body.
    pub fn section(&self) -> Option<Section> {
        match &self.kind {
            Kind::Beam { section, .. } | Kind::Body(Body { section, .. }) => Some(*section),
            Kind::Panel { .. } => None,
        }
    }

    /// Refuses non-finite, zero, negative and absurdly large numbers.
    /// Checks the outline of a panel that comes from a file. If there is no work left for it, it stays as it
    /// is: see [`Element::is_checked`].
    pub fn check_outline(&mut self, work: &mut OutlineWork) -> Result<()> {
        let Kind::Panel { outline, .. } = &mut self.kind else {
            return Ok(());
        };
        match outline.check(work) {
            Err(GeomError::TooIntricate) => Ok(()),
            checked => Ok(checked?),
        }
    }

    /// Whether its outline is known to cross itself nowhere.
    pub fn is_checked(&self) -> bool {
        !matches!(&self.kind, Kind::Panel { outline, .. } if !outline.is_checked())
    }

    pub fn validate(&self) -> Result<()> {
        let origin = self.frame.origin();
        for coordinate in [origin.x, origin.y, origin.z] {
            bounded(coordinate, MAX_COORDINATE, "position")?;
        }
        match &self.kind {
            Kind::Beam { section, length } => {
                section.validate()?;
                positive_bounded(*length, MAX_DIMENSION, "length")?;
            }
            Kind::Panel { outline, thickness } => {
                positive_bounded(*thickness, MAX_DIMENSION, "thickness")?;
                let corners = outline
                    .outer()
                    .iter()
                    .chain(outline.holes().iter().flatten());
                for corner in corners {
                    bounded(corner.x, MAX_DIMENSION, "outline")?;
                    bounded(corner.y, MAX_DIMENSION, "outline")?;
                }
            }
            Kind::Body(body) => body.validate()?,
        }
        Ok(())
    }
}
