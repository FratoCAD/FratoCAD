//! The coordinate system of a BTLx part and its reference sides.
//!
//! Part coordinates: X along the length, Y across the part's height, Z across its width, the part
//! filling `0..=length`, `0..=hy`, `0..=wz`. Each of the six sides has its own system: X and Y lie
//! in the side, Z points out of the material, so depths are measured along `-Z`.
//!
//! | side | origin | X | Y | Z (out) | lies at |
//! |---|---|---|---|---|---|
//! | 1 | (0, 0, 0) | X | Z | -Y | Y = 0 |
//! | 2 | (0, hy, 0) | X | -Y | -Z | Z = 0 |
//! | 3 | (0, hy, wz) | X | -Z | Y | Y = hy |
//! | 4 | (0, 0, wz) | X | Y | Z | Z = wz |
//! | 5 | (0, 0, 0) | Z | Y | -X | X = 0 |
//! | 6 | (length, hy, 0) | Z | -Y | X | X = length |
//!
//! `hy` is the BTLx height and `wz` the BTLx width. As in the files that other programs know, a bar
//! has its smaller side as the width, however it lies, and side 1 below. A panel has its thickness
//! as the height and its outline on side 3. [`Dims::place`] says how the part lies in our element.

use frato_geom::{Cut, DVec2, DVec3, Frame, Plane, Shape};

use crate::bounds::Bound;

#[derive(Debug, Clone, Copy)]
pub(crate) struct RefSide {
    pub o: DVec3,
    pub x: DVec3,
    pub y: DVec3,
    /// Out of the material.
    pub z: DVec3,
}

impl RefSide {
    /// A point in the part's coordinates, as this side sees it.
    pub fn coords(&self, p: DVec3) -> DVec3 {
        self.vector(p - self.o)
    }

    /// A direction in the part's coordinates, as this side sees it.
    pub fn vector(&self, v: DVec3) -> DVec3 {
        DVec3::new(self.x.dot(v), self.y.dot(v), self.z.dot(v))
    }
}

/// The size of a part and how it lies in the element.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Dims {
    pub length: f64,
    pub hy: f64,
    pub wz: f64,
    /// The part's own system, given in the element's local frame.
    pub place: Frame,
}

/// Two sides of a section that differ by no more than this are equal, in millimetres.
const SQUARE: f64 = 1e-6;

impl Dims {
    /// A bar whose section fills `0..=width` along the local Y and `0..=height` along the local Z,
    /// from `-before` on along X. Of the ways in which the larger side is the part's height (all
    /// four if it is square) it is the one whose Y points up the most in the building; if several
    /// do, as in a post, the first one.
    pub fn bar(
        element: &Frame,
        (width, height): (f64, f64),
        length: f64,
        before: f64,
    ) -> Option<Self> {
        let ways = [
            (DVec3::Z, (width, 0.0), height, width),
            (DVec3::Y, (0.0, 0.0), width, height),
            (DVec3::NEG_Z, (0.0, height), height, width),
            (DVec3::NEG_Y, (width, height), width, height),
        ];
        let (_, (y, corner, hy, wz)) = ways
            .into_iter()
            .filter(|(_, _, hy, wz)| *hy >= *wz - SQUARE)
            .map(|way| (element.vector_to_world(way.0).z, way))
            .reduce(|best, next| if next.0 > best.0 + 1e-9 { next } else { best })?;
        let origin = DVec3::new(-before, corner.0, corner.1);
        let place = Frame::new(origin, DVec3::X, y).ok()?;
        Some(Self {
            length,
            hy,
            wz,
            place,
        })
    }

    /// A panel whose outline lies between `low` and `high`, from the local Z = 0 on upwards. The X
    /// and Y of its side 3 are those of the element.
    pub fn panel(low: DVec2, high: DVec2, thickness: f64) -> Option<Self> {
        let origin = DVec3::new(low.x, high.y, 0.0);
        Some(Self {
            length: high.x - low.x,
            hy: thickness,
            wz: high.y - low.y,
            place: Frame::new(origin, DVec3::X, DVec3::Z).ok()?,
        })
    }

    pub fn side(&self, id: u8) -> Option<RefSide> {
        let (l, h, w) = (self.length, self.hy, self.wz);
        let s = |o: [f64; 3], x: DVec3, y: DVec3, z: DVec3| RefSide {
            o: DVec3::new(o[0], o[1], o[2]),
            x,
            y,
            z,
        };
        Some(match id {
            1 => s([0.0, 0.0, 0.0], DVec3::X, DVec3::Z, DVec3::NEG_Y),
            2 => s([0.0, h, 0.0], DVec3::X, DVec3::NEG_Y, DVec3::NEG_Z),
            3 => s([0.0, h, w], DVec3::X, DVec3::NEG_Z, DVec3::Y),
            4 => s([0.0, 0.0, w], DVec3::X, DVec3::Y, DVec3::Z),
            5 => s([0.0, 0.0, 0.0], DVec3::Z, DVec3::Y, DVec3::NEG_X),
            6 => s([l, h, 0.0], DVec3::Z, DVec3::NEG_Y, DVec3::X),
            _ => return None,
        })
    }

    /// The extent of a side along its own X and Y.
    pub fn side_size(&self, id: u8) -> (f64, f64) {
        match id {
            1 | 3 => (self.length, self.wz),
            2 | 4 => (self.length, self.hy),
            _ => (self.wz, self.hy),
        }
    }

    /// How far the part reaches below a side.
    pub fn thickness(&self, id: u8) -> f64 {
        match id {
            1 | 3 => self.hy,
            2 | 4 => self.wz,
            _ => self.length,
        }
    }

    /// The corners of the part, as a side sees them.
    pub fn corners(&self, id: u8) -> Vec<DVec3> {
        let (x, y) = self.side_size(id);
        let z = -self.thickness(id);
        [0.0, x]
            .iter()
            .flat_map(|x| [0.0, y].map(|y| (*x, y)))
            .flat_map(|(x, y)| [0.0, z].map(|z| DVec3::new(x, y, z)))
            .collect()
    }

    /// The faces of the blank, their normals pointing into the wood.
    pub fn bounds(&self) -> [Bound; 6] {
        let far = DVec3::new(self.length, self.hy, self.wz);
        [
            Bound::new(DVec3::X, DVec3::ZERO),
            Bound::new(DVec3::Y, DVec3::ZERO),
            Bound::new(DVec3::Z, DVec3::ZERO),
            Bound::new(DVec3::NEG_X, far),
            Bound::new(DVec3::NEG_Y, far),
            Bound::new(DVec3::NEG_Z, far),
        ]
    }

    /// A point given in the element's local frame, in part coordinates.
    pub fn to_part(self, local: DVec3) -> DVec3 {
        self.place.point_to_local(local)
    }

    /// The same for a direction.
    pub fn way_in_part(self, local: DVec3) -> DVec3 {
        self.place.vector_to_local(local)
    }

    /// The same for a cut.
    pub fn cut_in_part(&self, cut: &Cut) -> frato_geom::Result<Cut> {
        let shape = match cut {
            Cut::Trim(plane) => {
                let origin = self.to_part(plane.origin());
                let plane = Plane::new(origin, self.way_in_part(plane.normal()))?;
                return Ok(Cut::Trim(plane));
            }
            Cut::Remove(shape) => shape,
        };
        let mut shape = shape.clone();
        let (Shape::Block { frame, .. }
        | Shape::Prism { frame, .. }
        | Shape::Cylinder { frame, .. }
        | Shape::Body { frame, .. }) = &mut shape;
        *frame = self.place.relative(frame)?;
        Ok(Cut::Remove(shape))
    }
}
