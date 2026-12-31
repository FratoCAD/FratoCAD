//! A profile along one long edge of a timber: rounded, hollowed out, an S or a rebate. It is given from the edge and from
//! both ends, so nothing has to be moved when the timber changes.

use frato_geom::{Cut, DVec2, DVec3, Frame, Region, Shape};
use serde::{Deserialize, Serialize};

use crate::element::{Element, ElementId, Kind, MAX_DIMENSION, Section};
use crate::error::{ModelError, Result, limits, positive_bounded};
use crate::geometry::{OVERSHOOT, Solve};
use crate::head::HeadShape;
use crate::joint::Face;
use crate::part::IssueKind;
use crate::solve::Contribution;

/// Lengths below this are nothing, in millimetres.
const NOTHING: f64 = 1e-6;

/// `size` counts from the edge across the top or the underside, `depth` from there along the side. A curve whose `depth` is
/// another one is part of an ellipse.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EdgeProfile {
    pub element: ElementId,
    /// The top or the underside, [`Face::ZMax`] or [`Face::ZMin`], and the side that meets it in the edge,
    /// [`Face::YMin`] or [`Face::YMax`].
    pub edge: [Face; 2],
    /// Its line goes from the side to the top or the underside, as that of a head goes from the end face to the side. A
    /// slope is a [`Chamfer`](crate::Chamfer) and none of these.
    pub shape: HeadShape,
    pub size: f64,
    pub depth: f64,
    /// So much of the edge stays at the start and at the end of the timber.
    pub stops: [f64; 2],
}

impl EdgeProfile {
    pub(crate) fn validate(&self) -> Result<()> {
        if !matches!(
            self.edge,
            [Face::ZMin | Face::ZMax, Face::YMin | Face::YMax]
        ) {
            return Err(ModelError::Invalid("a profile runs along a long edge"));
        }
        if self.shape == HeadShape::Slope {
            return Err(ModelError::Invalid("a slope along an edge is a chamfer"));
        }
        positive_bounded(self.size, MAX_DIMENSION, "profile size")?;
        positive_bounded(self.depth, MAX_DIMENSION, "profile depth")?;
        for stop in self.stops {
            if !(0.0..=MAX_DIMENSION).contains(&stop) {
                return Err(limits("distance", stop, (0.0, MAX_DIMENSION), false));
            }
        }
        Ok(())
    }

    /// The same one on both parts of a timber `length` long that is cut across: the first part ends at `kept`, the second one
    /// begins at `from`. Where the cut is there is no stop. `None` where nothing of it is left.
    pub fn divided(&self, length: f64, (kept, from): (f64, f64)) -> [Option<Self>; 2] {
        let [start, end] = self.stops;
        let stop = length - end;
        let first = Self {
            stops: [start, (kept - stop).max(0.0)],
            ..*self
        };
        let second = Self {
            stops: [(start - from).max(0.0), end],
            ..*self
        };
        [
            (start < kept - NOTHING).then_some(first),
            (stop > from + NOTHING).then_some(second),
        ]
    }

    /// This one and another one as one, if they are alike and nothing of the edge lies between them.
    pub fn joined(&self, other: &Self, length: f64) -> Option<Self> {
        let ([start, end], [from, to]) = (self.stops, other.stops);
        let meet = |stop: f64, from: f64| from <= length - stop + NOTHING;
        let stops = (meet(end, from) && meet(to, start)).then(|| [start.min(from), end.min(to)])?;
        let like = Self {
            stops: self.stops,
            ..*other
        };
        (like == *self).then_some(Self { stops, ..*self })
    }

    pub(crate) fn solve(&self, element: &Element, range: (f64, f64)) -> Solve<Contribution> {
        let Kind::Beam {
            length,
            section: Section::Rect { width, height },
            ..
        } = element.kind
        else {
            return Err(IssueKind::UnsupportedSection);
        };
        let within = |name, value: f64, high: f64| {
            if value < high - NOTHING {
                return Ok(());
            }
            Err(IssueKind::SizeOutside {
                name,
                value,
                low: 0.0,
                high,
            })
        };
        within("profile size", self.size, width)?;
        within("profile depth", self.depth, height)?;
        let [start, end] = self.stops;
        within("profile stops", start + end, length)?;

        // The outline lies across the timber, in Y and Z; what is open goes beyond the wood.
        let far = |face: Face| self.edge.contains(&face);
        let (corner, into) = (
            DVec2::new(
                if far(Face::YMax) { width } else { 0.0 },
                if far(Face::ZMax) { height } else { 0.0 },
            ),
            DVec2::new(
                if far(Face::YMax) { -1.0 } else { 1.0 },
                if far(Face::ZMax) { -1.0 } else { 1.0 },
            ),
        );
        let at = |x: f64, z: f64| corner + into * DVec2::new(x, z);
        let line = self.shape.line(self.size.max(self.depth)).into_iter();
        let mut outline: Vec<DVec2> = line
            .map(|p| at(p.x * self.size, p.y * self.depth))
            .collect();
        outline.extend([
            at(self.size, -OVERSHOOT),
            at(-OVERSHOOT, -OVERSHOOT),
            at(-OVERSHOOT, self.depth),
        ]);
        let from = if start > NOTHING {
            start
        } else {
            range.0 - OVERSHOOT
        };
        let to = if end > NOTHING {
            length - end
        } else {
            range.1 + OVERSHOOT
        };
        let frame = Frame::new(DVec3::X * from, DVec3::Y, DVec3::Z)?;
        let region = Region::new(outline, Vec::new())?;
        Ok(Contribution {
            cuts: vec![Cut::Remove(Shape::prism(frame, region, to - from)?)],
            ..Contribution::default()
        })
    }
}
