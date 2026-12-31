use std::f64::consts::PI;

use glam::DVec3;

use crate::{Frame, Plane, Region, Result, SharedBrep, positive};

/// The description of a simple solid. The kernel adapter builds the exact body from it.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// From the frame's origin along its positive axes.
    Block { frame: Frame, size: DVec3 },
    /// The region lies in the frame's XY plane and grows along Z.
    Prism {
        frame: Frame,
        region: Region,
        height: f64,
    },
    /// The axis is the frame's Z axis, starting at the origin.
    Cylinder {
        frame: Frame,
        radius: f64,
        height: f64,
    },
    /// Made by another program and given in `frame`.
    Body { frame: Frame, brep: SharedBrep },
}

impl Shape {
    pub fn block(frame: Frame, size: DVec3) -> Result<Self> {
        positive(size.x, "length")?;
        positive(size.y, "width")?;
        positive(size.z, "height")?;
        Ok(Self::Block { frame, size })
    }

    pub fn prism(frame: Frame, region: Region, height: f64) -> Result<Self> {
        positive(height, "height")?;
        Ok(Self::Prism {
            frame,
            region,
            height,
        })
    }

    pub fn cylinder(frame: Frame, radius: f64, height: f64) -> Result<Self> {
        positive(radius, "radius")?;
        positive(height, "height")?;
        Ok(Self::Cylinder {
            frame,
            radius,
            height,
        })
    }

    /// The volume of the shape alone, before it meets any other body. For a body from another program
    /// it is that of the box around it, the least it can be sawn from, and nothing if the body is an
    /// open surface: what a body really holds only the kernel can tell.
    pub fn volume(&self) -> f64 {
        match self {
            Self::Block { size, .. } => size.x * size.y * size.z,
            Self::Prism { region, height, .. } => region.area() * height,
            Self::Cylinder { radius, height, .. } => PI * radius * radius * height,
            Self::Body { brep, .. } if brep.is_closed() => {
                let size = brep.bounds().map_or(DVec3::ZERO, |bounds| bounds.size());
                size.x * size.y * size.z
            }
            Self::Body { .. } => 0.0,
        }
    }

    pub fn frame(&self) -> &Frame {
        match self {
            Self::Block { frame, .. }
            | Self::Prism { frame, .. }
            | Self::Cylinder { frame, .. }
            | Self::Body { frame, .. } => frame,
        }
    }
}

/// One step that takes material away from a blank.
#[derive(Debug, Clone, PartialEq)]
pub enum Cut {
    /// Removes the material inside the shape.
    Remove(Shape),
    /// Removes the material on the side the plane's normal points to.
    Trim(Plane),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GeomError;

    #[test]
    fn volumes_match_hand_calculation() {
        let block = Shape::block(Frame::WORLD, DVec3::new(5000.0, 120.0, 240.0)).unwrap();
        assert_eq!(block.volume(), 144_000_000.0);
        let region = Region::rectangle(40.0, 80.0).unwrap();
        let prism = Shape::prism(Frame::WORLD, region, 140.0).unwrap();
        assert_eq!(prism.volume(), 448_000.0);
        let hole = Shape::cylinder(Frame::WORLD, 10.0, 120.0).unwrap();
        assert!((hole.volume() - 37_699.111_843).abs() < 1e-5);
    }

    #[test]
    fn hostile_sizes_are_refused() {
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(Shape::block(Frame::WORLD, DVec3::new(1.0, bad, 1.0)).is_err());
            assert!(Shape::cylinder(Frame::WORLD, bad, 1.0).is_err());
        }
        assert_eq!(
            Region::rectangle(0.0, 1.0),
            Err(GeomError::NotPositive("width"))
        );
    }
}
