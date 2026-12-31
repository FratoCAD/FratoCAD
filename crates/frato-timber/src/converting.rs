//! Makes a panel of a squared timber and the other way round. The wood stays where it is.

use frato_geom::{DVec2, DVec3, Frame, Region};

use crate::body_axes::stays_with_axes;
use crate::element::{Element, ElementId, Kind, Section};
use crate::error::{ModelError, Result};
use crate::joint::Joint;
use crate::model::Model;

/// Lengths that differ by less are the same, in millimetres.
const SAME: f64 = 1e-6;
/// An outline fills the rectangle around it if no more of it is missing, as a share.
const FULL: f64 = 1e-9;

impl Element {
    /// The same wood as a panel: as thick as the timber is on its narrow side, and drawn on the lower one of its broad
    /// faces if it lies flat.
    pub fn as_panel(&self) -> Result<Self> {
        let Kind::Beam {
            section: Section::Rect { width, height },
            length,
        } = self.kind
        else {
            return Err(ModelError::Invalid(
                "only a squared timber can become a panel",
            ));
        };
        let (frame, breadth, thickness) = if height <= width {
            (self.frame, width, height)
        } else {
            let corner = self.frame.point_to_world(DVec3::Y * width);
            let frame = Frame::new(corner, self.frame.x(), self.frame.z())?;
            (frame, height, width)
        };
        let outline = Region::rectangle(length, breadth)?;
        self.with(frame, Kind::Panel { outline, thickness })
    }

    /// The same wood as a timber along the longer side of a panel. Its height is what stands up more steeply; if nothing
    /// does, the larger one.
    pub fn as_beam(&self) -> Result<Self> {
        let Kind::Panel { outline, thickness } = &self.kind else {
            return Err(ModelError::Invalid("only a panel can become a timber"));
        };
        let [mut low, mut size, mut along] =
            around(outline).ok_or(ModelError::Invalid("the outline is no rectangle"))?;
        if size.y > size.x + SAME {
            // A quarter turn: what was across runs along now.
            low = DVec2::new(low.y, -low.x - size.x);
            size = DVec2::new(size.y, size.x);
            along = along.perp();
        }
        let out = |v: DVec2| v.extend(0.0);
        let across = along.perp();
        let corner = out(along * low.x + across * low.y);
        let rise = |v: DVec3| self.frame.vector_to_world(v).z;
        let (side, up) = (rise(out(across)), rise(DVec3::Z));
        let is_on_edge = if (side.abs() - up.abs()).abs() > SAME {
            side.abs() > up.abs()
        } else {
            size.y > *thickness
        };
        // The height runs upwards, and the corner is the one from which width and height grow.
        let (y, corner, section) = if is_on_edge {
            let is_up = side >= -SAME;
            let corner = if is_up {
                corner + DVec3::Z * *thickness
            } else {
                corner + out(across * size.y)
            };
            let y = if is_up { -DVec3::Z } else { DVec3::Z };
            (y, corner, (*thickness, size.y))
        } else if up >= -SAME {
            (out(across), corner, (size.y, *thickness))
        } else {
            let far = corner + out(across * size.y) + DVec3::Z * *thickness;
            (-out(across), far, (size.y, *thickness))
        };
        let frame = Frame::new(
            self.frame.point_to_world(corner),
            self.frame.vector_to_world(out(along)),
            self.frame.vector_to_world(y),
        )?;
        let section = Section::Rect {
            width: section.0,
            height: section.1,
        };
        let length = size.x;
        self.with(frame, Kind::Beam { section, length })
    }

    fn with(&self, frame: Frame, kind: Kind) -> Result<Self> {
        let next = Self {
            frame,
            kind,
            ..self.clone()
        };
        next.validate()?;
        Ok(next)
    }
}

/// The rectangle that an outline fills: its low corner, its size and the direction of its longest edge. The first two are
/// measured along that direction and square to it. `None` if it is another shape or has holes.
fn around(outline: &Region) -> Option<[DVec2; 3]> {
    if !outline.holes().is_empty() {
        return None;
    }
    let corners = outline.outer();
    let onwards = corners.iter().cycle().skip(1);
    let edges = corners.iter().zip(onwards).map(|(a, b)| *b - *a);
    let longest = edges.reduce(|a, b| if b.length() > a.length() + SAME { b } else { a })?;
    let along = longest.try_normalize()?;
    // As the panel runs, so that there and back is the same.
    let is_back = along.x < -SAME || along.x <= SAME && along.y < 0.0;
    let along = if is_back { -along } else { along };
    let across = along.perp();
    let seen = corners
        .iter()
        .map(|c| DVec2::new(c.dot(along), c.dot(across)));
    let (low, high) = seen.fold((DVec2::MAX, DVec2::MIN), |(low, high), c| {
        (low.min(c), high.max(c))
    });
    let size = high - low;
    let missing = size.x * size.y - outline.area().abs();
    (missing <= FULL * size.x * size.y).then_some([low, size, along])
}

impl Model {
    /// Puts `next`, the same wood as another kind of part, in the place of an element. Cuts, notches, bores and fasteners
    /// stay where they are in the wood. Joints that need the kind it was go with it; the answer includes those that stay on other pieces.
    pub fn convert_element(&mut self, id: ElementId, next: Element) -> Result<Vec<Joint>> {
        let named = self.joints().filter(|joint| joint.elements().contains(&id));
        let (kept, gone): (Vec<_>, Vec<_>) = named.cloned().partition(stays_with_axes);
        for joint in &gone {
            if let Some(rest) = joint.within(&|other| other != id) {
                self.rename_joint(rest)?;
            } else {
                self.remove_joint(joint.id)?;
            }
        }
        self.turn_axes(id, next)?;
        for joint in kept {
            self.set_bound(joint.id, None);
            self.bind(joint.id, None, None);
        }
        Ok(gone)
    }
}
