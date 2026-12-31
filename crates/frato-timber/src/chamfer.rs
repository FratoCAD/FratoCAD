//! A chamfer ("Fase") along one long edge of a timber. It is a [`Recess`] whose bevel runs along the timber, so
//! that everything that knows notches knows it as well; what makes it a chamfer is read back from its planes.

use std::ops::RangeInclusive;

use frato_geom::DVec3;

use crate::element::{Element, ElementId, Kind, MAX_DIMENSION, Section};
use crate::error::{ModelError, Result, limits, positive_bounded};
use crate::joint::Face;
use crate::recess::{Recess, RecessSide};

/// Between the chamfer and the top or the underside: 5 to 85 degrees.
pub const CHAMFER_ANGLES: RangeInclusive<f64> = 0.087_266_462_599_716_47..=1.483_529_864_195_18;
/// Directions that differ by less are the same, and lengths are nothing.
const SAME: f64 = 1e-9;

/// A chamfer as it is measured on a timber with a rectangular section.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chamfer {
    /// The top or the underside, [`Face::ZMax`] or [`Face::ZMin`], and the side that meets it in the edge,
    /// [`Face::YMin`] or [`Face::YMax`].
    pub edge: [Face; 2],
    /// From the edge across the top or the underside.
    pub size: f64,
    /// Between the chamfer and the top or the underside, in radians.
    pub angle: f64,
    /// So much of the edge stays at the start and at the end of the timber.
    pub stops: [f64; 2],
}

/// The length and the section of a timber that has long edges.
fn measures(element: &Element) -> Option<(f64, DVec3)> {
    match &element.kind {
        Kind::Beam {
            length,
            section: Section::Rect { width, height },
            ..
        } => Some((*length, DVec3::new(0.0, *width, *height))),
        _ => None,
    }
}

impl Chamfer {
    /// The planes of this chamfer in an element. Along the whole edge there is only the bevel; as a notch lies
    /// between two planes at least, it is named twice then, which older versions read as well.
    pub fn recess(&self, id: ElementId, element: &Element) -> Result<Recess> {
        let (length, section) = measures(element).ok_or(ModelError::Invalid(
            "only a timber with a rectangular section has edges to chamfer",
        ))?;
        let up = match self.edge {
            [Face::ZMin, Face::YMin | Face::YMax] => 0.0,
            [Face::ZMax, Face::YMin | Face::YMax] => 1.0,
            _ => return Err(ModelError::Invalid("a chamfer runs along a long edge")),
        };
        let beside = if self.edge.contains(&Face::YMax) {
            1.0
        } else {
            0.0
        };
        if !CHAMFER_ANGLES.contains(&self.angle) {
            let (low, high) = (*CHAMFER_ANGLES.start(), *CHAMFER_ANGLES.end());
            return Err(limits("chamfer angle", self.angle, (low, high), false));
        }
        let size = positive_bounded(self.size, section.y, "chamfer size")?;
        positive_bounded(size * self.angle.tan(), section.z, "chamfer depth")?;
        let edge = section * DVec3::new(0.0, beside, up);
        let out = DVec3::new(0.0, beside, up) * 2.0 - DVec3::new(0.0, 1.0, 1.0);
        let (sin, cos) = self.angle.sin_cos();
        let bevel = RecessSide {
            point: edge - DVec3::Y * out.y * size,
            away: out * DVec3::new(0.0, sin, cos),
        };
        let mut sides = vec![bevel];
        let [start, end] = self.stops;
        for stop in self.stops {
            if !(0.0..=MAX_DIMENSION).contains(&stop) {
                return Err(limits("distance", stop, (0.0, MAX_DIMENSION), false));
            }
        }
        if start + end >= length - SAME {
            return Err(ModelError::Invalid(
                "nothing is left of the chamfer between its ends",
            ));
        }
        let stops = [(start, start, DVec3::X), (end, length - end, DVec3::NEG_X)];
        for (stop, x, away) in stops {
            if stop > SAME {
                let point = DVec3::X * x;
                sides.push(RecessSide { point, away });
            }
        }
        if sides.len() < 2 {
            sides.push(bevel);
        }
        Ok(Recess {
            element: id,
            sides,
            counted: None,
        })
    }

    /// The measures of a notch that is a chamfer in this element.
    pub fn of(recess: &Recess, element: &Element) -> Option<Self> {
        let (length, section) = measures(element)?;
        let mut stops = [0.0_f64; 2];
        let mut bevel: Option<(DVec3, f64)> = None;
        for side in &recess.sides {
            let away = side.away.try_normalize()?;
            if away.x.abs() > 1.0 - SAME {
                let [start, end] = &mut stops;
                if away.x > 0.0 {
                    *start = start.max(side.point.x);
                } else {
                    *end = end.max(length - side.point.x);
                }
                continue;
            }
            let level = away.dot(side.point);
            let is_same = |(other, at): (DVec3, f64)| {
                other.distance(away) < SAME && (at - level).abs() < SAME * MAX_DIMENSION
            };
            if away.x.abs() > SAME || !bevel.is_none_or(is_same) {
                return None;
            }
            bevel.get_or_insert((away, level));
        }
        let (away, level) = bevel?;
        let (beside, up) = (away.y > 0.0, away.z > 0.0);
        let at = |is_far: bool, far: f64| if is_far { far } else { 0.0 };
        let edge = DVec3::new(0.0, at(beside, section.y), at(up, section.z));
        let (sin, cos) = (away.y.abs(), away.z.abs());
        let angle = sin.atan2(cos);
        if !CHAMFER_ANGLES.contains(&angle) {
            return None;
        }
        let over = away.dot(edge) - level;
        let is_in = over > SAME && over / sin <= section.y + SAME && over / cos <= section.z + SAME;
        is_in.then_some(Self {
            edge: [
                if up { Face::ZMax } else { Face::ZMin },
                if beside { Face::YMax } else { Face::YMin },
            ],
            size: over / sin,
            angle,
            stops,
        })
    }

    /// A chamfer keeps its measures from the edge and from both ends when its timber gets another length or section.
    /// `None` for any other notch, and where it does not fit any more.
    pub(crate) fn kept(recess: &Recess, before: &Element, after: &Element) -> Option<Recess> {
        if before.kind == after.kind {
            return None;
        }
        let next = Self::of(recess, before)?.recess(recess.element, after);
        next.ok()
    }
}
