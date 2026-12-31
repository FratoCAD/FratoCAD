//! Elements whose shape was made by another program.

use std::collections::BTreeMap;

use frato_geom::{DVec3, Plane, SharedBrep};
use serde::{Deserialize, Serialize};

use crate::element::{Element, ElementId, Kind, MAX_DIMENSION, Section};
use crate::error::{ModelError, Result, positive_bounded};
use crate::joint::Flip;
use crate::steel_profile::{self, SteelProfile};

/// Longest name of a source, in letters.
const MOST_LETTERS: usize = 200;

/// A solid as another program made it, or a beam of steel. Its shape is given; joints can take material away from
/// it, but they never make it longer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Body {
    /// The timber it is cut from, for lists, and for joints that look for a side of it: from the
    /// origin of the element's frame, `length` along X, the section as with a beam.
    pub section: Section,
    pub length: f64,
    /// In the element's frame. The model writes it to a file beside the elements, because many of
    /// them share one.
    #[serde(skip)]
    pub brep: SharedBrep,
    /// The program it comes from, such as `cadwork 30.0`.
    #[serde(default)]
    pub source: String,
    /// The profile it was made with here: with it the body can be made anew in another length.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "steel_profile::from_file"
    )]
    pub profile: Option<SteelProfile>,
}

impl Body {
    /// Length, width and height of the timber it is cut from.
    pub fn size(&self) -> DVec3 {
        DVec3::new(self.length, self.section.width(), self.section.height())
    }

    /// Whether it encloses anything. What is open, such as a surface, can only be shown: it has no
    /// volume, and nothing can be cut from it.
    pub fn is_solid(&self) -> bool {
        self.brep.is_closed()
    }

    pub(crate) fn validate(&self) -> Result<()> {
        self.section.validate()?;
        positive_bounded(self.length, MAX_DIMENSION, "length")?;
        if self.source.chars().count() > MOST_LETTERS {
            return Err(ModelError::OutOfRange("source"));
        }
        let bounds = self
            .brep
            .bounds()
            .ok_or(ModelError::Invalid("a body needs faces or edges"))?;
        if bounds.min.abs().max(bounds.max.abs()).max_element() > MAX_DIMENSION {
            return Err(ModelError::OutOfRange("body"));
        }
        Ok(())
    }

    /// The mirror image as it looks in the frame that `flip` stands for.
    pub(crate) fn mirrored(&self, flip: Flip) -> Result<Self> {
        if let Some(profile) = self.profile {
            return profile.mirrored(flip).body(self.length);
        }
        let (axis, extent) = match flip {
            Flip::Y(width) => (DVec3::Y, width),
            Flip::Z(height) => (DVec3::Z, height),
        };
        let brep = self
            .brep
            .mirrored(&Plane::new(axis * (extent / 2.0), axis)?)?;
        Ok(Self {
            brep: SharedBrep::new(brep)?,
            ..self.clone()
        })
    }
}

/// A shape in a file, with the elements that have it.
#[derive(Serialize, Deserialize)]
pub(crate) struct StoredShape {
    elements: Vec<ElementId>,
    brep: SharedBrep,
}

impl StoredShape {
    /// The shapes of all bodies, each once.
    pub fn collect<'a>(elements: impl Iterator<Item = (ElementId, &'a Element)>) -> Vec<Self> {
        let mut places = BTreeMap::new();
        let mut shapes: Vec<Self> = Vec::new();
        for (id, element) in elements {
            let Kind::Body(body) = &element.kind else {
                continue;
            };
            let place = *places.entry(body.brep.digest()).or_insert(shapes.len());
            match shapes.get_mut(place) {
                Some(shape) => shape.elements.push(id),
                None => shapes.push(Self {
                    elements: vec![id],
                    brep: body.brep.clone(),
                }),
            }
        }
        shapes
    }

    /// Gives the bodies among the elements their shapes back.
    pub fn hand_out(shapes: Vec<Self>, elements: &mut [(ElementId, Element)]) {
        let mut found: BTreeMap<ElementId, SharedBrep> = BTreeMap::new();
        for shape in shapes {
            let brep = &shape.brep;
            found.extend(shape.elements.iter().map(|id| (*id, brep.clone())));
        }
        for (id, element) in elements {
            if let Kind::Body(body) = &mut element.kind
                && let Some(brep) = found.remove(id)
            {
                body.brep = brep;
            }
        }
    }
}
