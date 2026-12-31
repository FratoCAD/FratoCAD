//! A plane that cuts away one end of the part: `JackRafterCut`.
//!
//! The processing trims the whole part at a plane through the point `(StartX, StartY,
//! StartDepth)` of its reference side. `Orientation` says which end goes (`end`: the side the
//! plane's normal points to is towards the end of the part). `Angle` and `Inclination` are the
//! interior angles of the material that stays: `Angle` on the reference side between the
//! reference edge and the cut line, `Inclination` between the reference side and the cut face.
//! Both are 90 degrees for a square cut. In the coordinates of the side (X along the edge, Y
//! across, Z out of the material), `h = 90 - Angle`, `v = 90 - Inclination` for `end`, the normal
//! of the removed side is `(cos h cos v, sin h cos v, -sin v)`; for `start` it is the same with
//! `h = Angle - 90`, `v = Inclination - 90`, all negated. We always put the point on the
//! reference edge (`StartY = StartDepth = 0`).

use frato_geom::DVec3;

use crate::bounds::Bound;
use crate::processing::{Fit, Processing, best};
use crate::reason::Reason;
use crate::side::Dims;

const MIN_ANGLE: f64 = 0.1;
const MAX_ANGLE: f64 = 179.9;
const LIMIT_X: f64 = 100_000.0;

/// How a cut face lies on a reference side.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Slant {
    /// What goes lies towards the end of the part, not towards its start.
    pub end: bool,
    /// Between the reference edge and the line of the cut, in the wood that stays, in degrees.
    pub angle: f64,
    /// Between the side and the cut face, in the wood that stays, in degrees.
    pub inclination: f64,
}

impl Slant {
    /// `normal` is a unit vector in the coordinates of the side and points to what goes. `None` if
    /// the face runs along the beam or BTLx has no such angles.
    pub fn of(normal: DVec3) -> Option<Self> {
        if normal.x.abs() < 1e-9 {
            return None;
        }
        let end = normal.x > 0.0;
        let up = normal.z.clamp(-1.0, 1.0).asin().to_degrees();
        let (angle, inclination) = if end {
            (90.0 - normal.y.atan2(normal.x).to_degrees(), 90.0 + up)
        } else {
            (90.0 + (-normal.y).atan2(-normal.x).to_degrees(), 90.0 + up)
        };
        let valid = |a: f64| (MIN_ANGLE - 1e-9..=MAX_ANGLE + 1e-9).contains(&a);
        (valid(angle) && valid(inclination)).then(|| Self {
            end,
            angle: angle.clamp(MIN_ANGLE, MAX_ANGLE),
            inclination: inclination.clamp(MIN_ANGLE, MAX_ANGLE),
        })
    }
}

/// `point` lies on the plane, `normal` points to the side that goes; both in part coordinates.
pub(crate) fn jack_rafter_cut(
    dims: &Dims,
    point: DVec3,
    normal: DVec3,
) -> Result<Processing, Reason> {
    let n = normal.normalize_or_zero();
    if n == DVec3::ZERO || !point.is_finite() {
        return Err(Reason::Degenerate);
    }
    // The side to which the plane stands closest to square.
    best(1..=4, |id| {
        let side = dims.side(id)?;
        let face = Bound::new(n, point).seen_from(&side);
        let slant = Slant::of(face.normal)?;
        let start_x = face.level / face.normal.x;
        (start_x.abs() <= LIMIT_X).then(|| Fit {
            deep: 0.0,
            off: face.normal.z.abs(),
            processing: Processing::new("JackRafterCut", id)
                .word("Orientation", if slant.end { "end" } else { "start" })
                .number("StartX", start_x)
                .number("StartY", 0.0)
                .number("StartDepth", 0.0)
                .number("Angle", slant.angle)
                .number("Inclination", slant.inclination),
        })
    })
    .map(|fit| fit.processing)
    .ok_or(Reason::AnglesOutOfRange)
}
