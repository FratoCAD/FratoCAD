//! A pocket that stands askew to every side of the part, or has leaning walls: `Pocket`.
//!
//! `(StartX, StartY)` and `StartDepth` below it is one corner of the floor. The axes of the floor
//! start as those of the side (X along the edge, Y across, Z out of the wood) and are turned about Z
//! by `Angle`, then about the new Y by `Inclination`, then about the new X by `Slope`, each time
//! right-handed. `Length` lies along the X found this way, `Width` along Y. The tilts are the
//! angles between the floor and the four walls inside the pocket: 90 degrees for an upright wall,
//! less where the pocket gets narrower towards its mouth. It is always open at the top.

use std::f64::consts::FRAC_PI_2;

use frato_geom::DVec3;

use crate::bounds::{Bound, SAME};
use crate::boxes::{CLEAR, limits};
use crate::processing::{Fit, Processing};
use crate::side::Dims;

/// A wall: where its foot lies along the axis that points into the pocket, and its tilt.
#[derive(Clone, Copy)]
struct Wall {
    foot: f64,
    tilt: f64,
}

pub(crate) fn pocket(dims: &Dims, faces: &[Bound], id: u8) -> Option<Fit> {
    let side = dims.side(id)?;
    let corners = dims.corners(id);
    let faces: Vec<Bound> = faces.iter().map(|face| face.seen_from(&side)).collect();
    let mut best: Option<Fit> = None;
    let mut keep = |fit: Option<Fit>| {
        if let Some(fit) = fit
            && best.as_ref().is_none_or(|b| fit.off < b.off - 1e-9)
        {
            best = Some(fit);
        }
    };
    for (at, floor) in faces.iter().enumerate() {
        if floor.normal.z > 0.1 {
            let mut walls = faces.clone();
            walls.remove(at);
            keep(on_floor(id, *floor, true, &walls, &corners));
        }
    }
    // Right through the part: the walls say which way.
    let first = faces.first()?.normal;
    let line = faces.iter().map(|f| first.cross(f.normal));
    let line = line.fold(
        DVec3::ZERO,
        |a, b| if b.length() > a.length() { b } else { a },
    );
    let up = if line.length() > 1e-6 {
        line.normalize() * line.z.signum()
    } else {
        DVec3::Z.reject_from_normalized(first).normalize_or_zero()
    };
    if up.z > 0.1 {
        let lowest = corners.iter().map(|c| c.dot(up)).fold(f64::MAX, f64::min);
        let floor = Bound {
            normal: up,
            level: lowest - CLEAR,
        };
        keep(on_floor(id, floor, false, &faces, &corners));
    }
    best
}

fn on_floor(
    id: u8,
    floor: Bound,
    limited: bool,
    walls: &[Bound],
    corners: &[DVec3],
) -> Option<Fit> {
    let up = floor.normal;
    // Into the pocket, along the floor.
    let inward = |wall: &Bound| (wall.normal - up * wall.normal.dot(up)).normalize_or_zero();
    let first = inward(walls.first()?);
    if first == DVec3::ZERO {
        return None;
    }
    let turned = up.cross(first);
    let x = if first.x.abs() >= turned.x.abs() {
        first
    } else {
        turned
    };
    let x = if x.x < 0.0 { -x } else { x };
    let y = up.cross(x);
    let mut found: [Option<Wall>; 4] = [None; 4];
    let ways = [x, -x, y, -y];
    for wall in walls {
        let way = inward(wall);
        let at = ways.iter().position(|w| w.dot(way) > SAME)?;
        let slot = found.get_mut(at)?;
        if slot.is_some() {
            return None;
        }
        let (out, over) = (wall.normal.dot(way), wall.normal.dot(up));
        *slot = Some(Wall {
            foot: (wall.level - over * floor.level) / out,
            tilt: out.atan2(-over),
        });
    }
    let open = |way: DVec3| Wall {
        foot: corners.iter().map(|c| c.dot(way)).fold(f64::MAX, f64::min) - CLEAR,
        tilt: FRAC_PI_2,
    };
    let there = found.map(|wall| wall.is_some());
    let mut walls = found
        .into_iter()
        .zip(ways)
        .map(|(wall, way)| wall.unwrap_or_else(|| open(way)));
    let (start, end, front, back) = (walls.next()?, walls.next()?, walls.next()?, walls.next()?);
    let (length, width) = (-end.foot - start.foot, -back.foot - front.foot);
    let corner = x * start.foot + y * front.foot + up * floor.level;
    let tilts = [start, end, front, back].map(|w| w.tilt.to_degrees());
    if !(0.0..=100_000.0).contains(&length)
        || !(0.0..=50_000.0).contains(&width)
        || corner.x.abs() > 100_000.0
        || corner.y.abs().max(corner.z.abs()) > 50_000.0
        || !tilts.iter().all(|t| (0.1..=179.9).contains(t))
    {
        return None;
    }
    let angle = x.y.atan2(x.x);
    let inclination = (-x.z).clamp(-1.0, 1.0).asin();
    let level = DVec3::new(-angle.sin(), angle.cos(), 0.0);
    let slope = y.dot(x.cross(level)).atan2(y.dot(level));
    let [tilt_start, tilt_end, tilt_front, tilt_back] = tilts;
    let [is_start, is_end, is_front, is_back] = there;
    let processing = Processing::new("Pocket", id)
        .number("StartX", corner.x)
        .number("StartY", corner.y)
        .number("StartDepth", -corner.z)
        .number("Angle", angle.to_degrees())
        .number("Inclination", inclination.to_degrees())
        .number("Slope", slope.to_degrees())
        .number("Length", length)
        .number("Width", width)
        .number("InternalAngle", 90.0)
        .number("TiltRefSide", tilt_front)
        .number("TiltEndSide", tilt_end)
        .number("TiltOppSide", tilt_back)
        .number("TiltStartSide", tilt_start)
        .element(limits([is_start, is_end, is_front, is_back, limited]));
    Some(Fit {
        deep: 0.0,
        off: 1.0 - up.z,
        processing,
    })
}
