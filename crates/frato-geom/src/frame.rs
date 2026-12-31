use glam::{DQuat, DVec3};
use serde::{Deserialize, Serialize};

use crate::{GeomError, Result};

const ORTHONORMAL_TOLERANCE: f64 = 1e-9;
const PARALLEL_TOLERANCE: f64 = 1e-12;

/// A right-handed orthonormal coordinate system.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawFrame", into = "RawFrame")]
pub struct Frame {
    origin: DVec3,
    x: DVec3,
    y: DVec3,
}

#[derive(Serialize, Deserialize)]
struct RawFrame {
    origin: DVec3,
    x: DVec3,
    y: DVec3,
}

impl From<Frame> for RawFrame {
    fn from(frame: Frame) -> Self {
        Self {
            origin: frame.origin,
            x: frame.x,
            y: frame.y,
        }
    }
}

impl TryFrom<RawFrame> for Frame {
    type Error = GeomError;

    /// Keeps axes that are already orthonormal bit for bit, so that saving a loaded model changes
    /// nothing.
    fn try_from(raw: RawFrame) -> Result<Self> {
        let orthonormal = (raw.x.length() - 1.0).abs() < ORTHONORMAL_TOLERANCE
            && (raw.y.length() - 1.0).abs() < ORTHONORMAL_TOLERANCE
            && raw.x.dot(raw.y).abs() < ORTHONORMAL_TOLERANCE;
        if orthonormal && raw.origin.is_finite() {
            Ok(Self {
                origin: raw.origin,
                x: raw.x,
                y: raw.y,
            })
        } else {
            Self::new(raw.origin, raw.x, raw.y)
        }
    }
}

impl Frame {
    pub const WORLD: Self = Self {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };

    /// X runs along `x_direction`; Y is the part of `y_hint` square to it.
    pub fn new(origin: DVec3, x_direction: DVec3, y_hint: DVec3) -> Result<Self> {
        if !origin.is_finite() {
            return Err(GeomError::NotFinite("origin"));
        }
        let x = unit(x_direction)?;
        let hint = unit(y_hint)?;
        let y = unit(hint - x * hint.dot(x))?;
        Ok(Self { origin, x, y })
    }

    pub fn origin(&self) -> DVec3 {
        self.origin
    }

    pub fn x(&self) -> DVec3 {
        self.x
    }

    pub fn y(&self) -> DVec3 {
        self.y
    }

    pub fn z(&self) -> DVec3 {
        self.x.cross(self.y)
    }

    /// The world position of a point given in this frame.
    pub fn point_to_world(&self, local: DVec3) -> DVec3 {
        self.origin + self.vector_to_world(local)
    }

    pub fn vector_to_world(&self, local: DVec3) -> DVec3 {
        self.x * local.x + self.y * local.y + self.z() * local.z
    }

    /// The position of a world point in this frame.
    pub fn point_to_local(&self, world: DVec3) -> DVec3 {
        self.vector_to_local(world - self.origin)
    }

    pub fn vector_to_local(&self, world: DVec3) -> DVec3 {
        DVec3::new(world.dot(self.x), world.dot(self.y), world.dot(self.z()))
    }

    /// `child`, given in this frame, expressed in the world.
    pub fn compose(&self, child: &Self) -> Result<Self> {
        Self::new(
            self.point_to_world(child.origin),
            self.vector_to_world(child.x),
            self.vector_to_world(child.y),
        )
    }

    /// `world`, given in the world, expressed in this frame.
    pub fn relative(&self, world: &Self) -> Result<Self> {
        Self::new(
            self.point_to_local(world.origin),
            self.vector_to_local(world.x),
            self.vector_to_local(world.y),
        )
    }

    pub fn moved(&self, by: DVec3) -> Result<Self> {
        let origin = self.origin + by;
        if origin.is_finite() {
            Ok(Self { origin, ..*self })
        } else {
            Err(GeomError::NotFinite("movement"))
        }
    }

    /// Turned about the axis through `centre`, counter-clockwise seen against `axis`.
    pub fn rotated(&self, centre: DVec3, axis: DVec3, angle: f64) -> Result<Self> {
        crate::finite(angle, "angle")?;
        let turn = DQuat::from_axis_angle(unit(axis)?, angle);
        Self::new(
            centre + turn * (self.origin - centre),
            turn * self.x,
            turn * self.y,
        )
    }
}

/// A plane with a direction. As a cut, the side the normal points to is removed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawPlane", into = "RawPlane")]
pub struct Plane {
    origin: DVec3,
    normal: DVec3,
}

#[derive(Serialize, Deserialize)]
struct RawPlane {
    origin: DVec3,
    normal: DVec3,
}

impl From<Plane> for RawPlane {
    fn from(plane: Plane) -> Self {
        Self {
            origin: plane.origin,
            normal: plane.normal,
        }
    }
}

impl TryFrom<RawPlane> for Plane {
    type Error = GeomError;

    fn try_from(raw: RawPlane) -> Result<Self> {
        if raw.origin.is_finite() && (raw.normal.length() - 1.0).abs() < ORTHONORMAL_TOLERANCE {
            Ok(Self {
                origin: raw.origin,
                normal: raw.normal,
            })
        } else {
            Self::new(raw.origin, raw.normal)
        }
    }
}

impl Plane {
    pub fn new(origin: DVec3, normal: DVec3) -> Result<Self> {
        if !origin.is_finite() {
            return Err(GeomError::NotFinite("origin"));
        }
        Ok(Self {
            origin,
            normal: unit(normal)?,
        })
    }

    pub fn origin(&self) -> DVec3 {
        self.origin
    }

    pub fn normal(&self) -> DVec3 {
        self.normal
    }

    /// Positive on the side the normal points to.
    pub fn signed_distance(&self, point: DVec3) -> f64 {
        (point - self.origin).dot(self.normal)
    }
}

fn unit(vector: DVec3) -> Result<DVec3> {
    if !vector.is_finite() {
        return Err(GeomError::NotFinite("direction"));
    }
    let length = vector.length();
    if length > PARALLEL_TOLERANCE {
        Ok(vector / length)
    } else {
        Err(GeomError::DegenerateFrame)
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use super::*;

    fn close(a: DVec3, b: DVec3) -> bool {
        (a - b).length() < 1e-9
    }

    #[test]
    fn axes_are_right_handed() {
        let frame = Frame::new(DVec3::ZERO, DVec3::X * 5.0, DVec3::new(3.0, 2.0, 0.0)).unwrap();
        assert!(close(frame.y(), DVec3::Y));
        assert!(close(frame.z(), DVec3::Z));
    }

    #[test]
    fn world_and_local_are_inverse() {
        let frame = Frame::new(
            DVec3::new(10.0, 20.0, 30.0),
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::Z,
        )
        .unwrap();
        let point = DVec3::new(-4.0, 7.0, 11.0);
        assert!(close(
            frame.point_to_world(frame.point_to_local(point)),
            point
        ));
        let other = Frame::new(DVec3::X, DVec3::Z, DVec3::X).unwrap();
        let back = frame.compose(&frame.relative(&other).unwrap()).unwrap();
        assert!(close(back.origin(), other.origin()));
        assert!(close(back.x(), other.x()));
        assert!(close(back.y(), other.y()));
    }

    #[test]
    fn rotation_is_counter_clockwise() {
        let turned = Frame::WORLD
            .moved(DVec3::X)
            .unwrap()
            .rotated(DVec3::ZERO, DVec3::Z, FRAC_PI_2)
            .unwrap();
        assert!(close(turned.origin(), DVec3::Y));
        assert!(close(turned.x(), DVec3::Y));
        assert!(close(turned.y(), DVec3::NEG_X));
    }

    #[test]
    fn bad_directions_are_refused() {
        let parallel = Frame::new(DVec3::ZERO, DVec3::X, DVec3::X);
        assert_eq!(parallel, Err(GeomError::DegenerateFrame));
        assert_eq!(
            Plane::new(DVec3::ZERO, DVec3::ZERO),
            Err(GeomError::DegenerateFrame)
        );
        assert!(Frame::new(DVec3::NAN, DVec3::X, DVec3::Y).is_err());
    }
}
