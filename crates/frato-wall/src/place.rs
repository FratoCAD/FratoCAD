//! The wall's own coordinates `(u, t, h)` and how boxes in them become frames in the world.

use frato_geom::{DVec2, DVec3, Frame};

use crate::edge::extent;
use crate::error::{Result, WallError};
use crate::model::{Side, StartEdge, Wall};

/// Tolerance for comparisons of lengths in millimetres.
pub(crate) const EPS: f64 = 1e-6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Axis {
    /// Along the base line.
    U,
    /// From the base line into the wall body.
    T,
    /// Up.
    H,
}

impl Axis {
    pub(crate) fn get(self, v: DVec3) -> f64 {
        match self {
            Self::U => v.x,
            Self::T => v.y,
            Self::H => v.z,
        }
    }

    pub(crate) fn set(self, v: &mut DVec3, value: f64) {
        match self {
            Self::U => v.x = value,
            Self::T => v.y = value,
            Self::H => v.z = value,
        }
    }

    fn third(self, other: Self) -> Option<Self> {
        match (self, other) {
            (Self::U, Self::T) | (Self::T, Self::U) => Some(Self::H),
            (Self::U, Self::H) | (Self::H, Self::U) => Some(Self::T),
            (Self::T, Self::H) | (Self::H, Self::T) => Some(Self::U),
            _ => None,
        }
    }
}

/// Where a wall stands.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WallGeo {
    pub origin: DVec3,
    /// Unit vector along the base line.
    pub d: DVec3,
    /// Unit vector from the base line into the wall body.
    pub b: DVec3,
    pub length: f64,
}

impl WallGeo {
    pub(crate) fn new(wall: &Wall) -> Result<Self> {
        let along = wall.end - wall.start;
        let length = along.length();
        if !length.is_finite() || length <= EPS {
            return Err(WallError::OutOfRange { what: "length" });
        }
        let unit = along / length;
        let left = frato_geom::DVec2::new(-unit.y, unit.x);
        let body = match wall.side {
            Side::Left => left,
            Side::Right => -left,
        };
        Ok(Self {
            origin: DVec3::new(wall.start.x, wall.start.y, wall.base),
            d: DVec3::new(unit.x, unit.y, 0.0),
            b: DVec3::new(body.x, body.y, 0.0),
            length,
        })
    }

    pub(crate) fn dir(&self, axis: Axis) -> DVec3 {
        match axis {
            Axis::U => self.d,
            Axis::T => self.b,
            Axis::H => DVec3::Z,
        }
    }

    /// The world position of a point given as `(u, t, h)`.
    pub(crate) fn world(&self, local: DVec3) -> DVec3 {
        self.origin + self.d * local.x + self.b * local.y + DVec3::Z * local.z
    }

    /// The direction in the world of one in the plane of the wall, `(u, h)`.
    pub(crate) fn along(&self, direction: DVec2) -> DVec3 {
        self.d * direction.x + DVec3::Z * direction.y
    }
}

/// A box placed as a beam: frame, section sides and length.
pub(crate) struct Placed {
    pub frame: Frame,
    pub width: f64,
    pub height: f64,
    pub length: f64,
}

/// The box `lo..hi` as a beam that is `length` along the axis of that name and `width` along the
/// other named axis; the section height is along the remaining axis. The origin is the corner
/// with the lowest value along the length and the width; along the remaining axis it is the
/// corner that the frame's Z axis points away from, so the section grows along Z.
pub(crate) fn place_box(
    geo: &WallGeo,
    lo: DVec3,
    hi: DVec3,
    length: Axis,
    width: Axis,
) -> Result<Placed> {
    let third = length
        .third(width)
        .ok_or(WallError::Geometry("two sides on one axis".to_owned()))?;
    let e_length = geo.dir(length);
    let e_width = geo.dir(width);
    let z = e_length.cross(e_width);
    let mut corner = lo;
    if z.dot(geo.dir(third)) < 0.0 {
        third.set(&mut corner, third.get(hi));
    }
    let frame = Frame::new(geo.world(corner), e_length, e_width)?;
    Ok(Placed {
        frame,
        width: width.get(hi) - width.get(lo),
        height: third.get(hi) - third.get(lo),
        length: length.get(hi) - length.get(lo),
    })
}

/// The blank around a shape in the plane of the wall that runs along `axis`. An upright one has its width
/// along the wall, any other one across it, as in [`place_box`]. `t` is the depth it fills.
pub(crate) fn place_shape(
    geo: &WallGeo,
    shape: &[DVec2],
    (t0, t1): (f64, f64),
    axis: DVec2,
    upright: bool,
) -> Result<Placed> {
    let side = if upright { -axis.perp() } else { axis.perp() };
    let (a0, a1) = extent(shape, axis);
    let (s0, s1) = extent(shape, side);
    let (e_axis, e_side) = (geo.along(axis), geo.along(side));
    let e_width = if upright { e_side } else { geo.b };
    let z = e_axis.cross(e_width);
    let (s, t) = if upright {
        (s0, if z.dot(geo.b) < 0.0 { t1 } else { t0 })
    } else {
        (if z.dot(e_side) < 0.0 { s1 } else { s0 }, t0)
    };
    let corner = axis * a0 + side * s;
    let origin = geo.world(DVec3::new(corner.x, t, corner.y));
    let (width, height) = if upright {
        (s1 - s0, t1 - t0)
    } else {
        (t1 - t0, s1 - s0)
    };
    Ok(Placed {
        frame: Frame::new(origin, e_axis, e_width)?,
        width,
        height,
        length: a1 - a0,
    })
}

/// All `reference + k * step` between `lo` and `hi`, ascending, with the number the grid line has
/// when counted away from the edge the grid starts at.
pub(crate) fn grid_lines(
    edge: StartEdge,
    wall_length: f64,
    step: f64,
    shift: f64,
    lo: f64,
    hi: f64,
) -> Vec<(i64, f64)> {
    let (reference, label_sign) = match edge {
        StartEdge::WallStart => (shift, 1),
        StartEdge::WallEnd => (wall_length - shift, -1),
        StartEdge::Grid(x) => (x + shift, 1),
    };
    if !step.is_finite()
        || step <= EPS
        || !reference.is_finite()
        || !lo.is_finite()
        || !hi.is_finite()
        || hi < lo
    {
        return Vec::new();
    }
    let first = ((lo - reference) / step - 1e-9).ceil();
    let last = ((hi - reference) / step + 1e-9).floor();
    if last - first >= 100_000.0 {
        return Vec::new();
    }
    let (first, last) = (first as i64, last as i64);
    (first..=last)
        .map(|k| (k * label_sign, reference + k as f64 * step))
        .collect()
}

/// `n` as part of a key: negative numbers read `m1`.
pub(crate) fn label(n: i64) -> String {
    if n < 0 {
        format!("m{}", -n)
    } else {
        n.to_string()
    }
}
