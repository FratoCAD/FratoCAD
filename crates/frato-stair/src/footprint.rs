//! What a timber covers seen from above, and how far it has to go until it is clear of another one.

use frato_geom::DVec2;

use crate::guard::GuardPart;
use crate::output::Body;

/// Timbers that reach into each other by no more than this touch, in mm.
const TOUCH: f64 = 0.01;
const PARALLEL: f64 = 1.0e-9;

/// The outline of a timber from above, and how high it reaches from where.
pub(crate) struct Footprint {
    pub ring: Vec<DVec2>,
    heights: [f64; 2],
}

impl Footprint {
    /// None for a board of any outline; a railing has none.
    pub fn of(part: &GuardPart) -> Option<Self> {
        let Body::Timber {
            length,
            width,
            height,
            cuts,
        } = &part.body
        else {
            return None;
        };
        let frame = part.frame;
        let foot = frame.origin();
        let [x, y, z] = [frame.x(), frame.y(), frame.z()].map(|axis| axis.truncate());
        let stands = frame.x().z > 0.5;
        let (first, second, up) = if stands {
            (y * *width, z * *height, *length)
        } else {
            (x * *length, y * *width, *height)
        };
        let from = foot.truncate();
        let mut ring = vec![from, from + first, from + first + second, from + second];
        for cut in cuts.iter().filter(|_| !stands) {
            let at = from + x * cut.point.x + y * cut.point.y;
            ring = clipped(&ring, at, x * cut.normal.x + y * cut.normal.y);
        }
        Some(Self {
            ring,
            heights: [foot.z, foot.z + up],
        })
    }

    /// How far this one has to go along `way` until it is clear of the other. None if it is.
    pub fn way_out(&self, other: &Self, way: DVec2) -> Option<f64> {
        let ([low, high], [foot, top]) = (self.heights, other.heights);
        if high.min(top) - low.max(foot) <= TOUCH {
            return None;
        }
        let mut least = f64::INFINITY;
        for ring in [&self.ring, &other.ring] {
            for (from, to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let Some(across) = (*to - *from).perp().try_normalize() else {
                    continue;
                };
                let ([a, b], [c, d]) = (reach(&self.ring, across), reach(&other.ring, across));
                if b.min(d) - a.max(c) <= TOUCH {
                    return None;
                }
                let speed = way.dot(across);
                if speed > PARALLEL {
                    least = least.min((d - a) / speed);
                } else if speed < -PARALLEL {
                    least = least.min((c - b) / speed);
                }
            }
        }
        Some(least)
    }

    /// How far it reaches beyond a line through `at`, to the side to which `out` points.
    pub fn beyond(&self, at: DVec2, out: DVec2) -> f64 {
        reach(&self.ring, out)[1] - at.dot(out)
    }
}

fn reach(ring: &[DVec2], way: DVec2) -> [f64; 2] {
    let places = ring.iter().map(|at| at.dot(way));
    places.fold([f64::MAX, f64::MIN], |[low, high], at| {
        [low.min(at), high.max(at)]
    })
}

/// The outline without what lies beyond a line through `at`, on the side to which `out` points.
fn clipped(ring: &[DVec2], at: DVec2, out: DVec2) -> Vec<DVec2> {
    let mut kept = Vec::with_capacity(ring.len() + 1);
    for (from, to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let (a, b) = ((*from - at).dot(out), (*to - at).dot(out));
        if a <= 0.0 {
            kept.push(*from);
        }
        if a * b < 0.0 {
            kept.push(from.lerp(*to, a / (a - b)));
        }
    }
    kept
}
