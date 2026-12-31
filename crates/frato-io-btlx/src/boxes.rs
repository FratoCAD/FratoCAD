//! A pocket with a flat floor: `Lap` where it opens at an edge or an end of the part, otherwise `Mortise`.
//!
//! `Lap`: a start face through `(StartX, 0)` on the reference edge, a floor square to that face, `Depth` below the side,
//! and a second face `Length` further on, parallel to the first. We write it only with an upright start face, so that the
//! floor is parallel to the side; with a leaning one the cut is a `Pocket`. The top is open. With front and back open it
//! runs across the whole width, otherwise from `StartY` on over `Width`. `Angle` and `Inclination` say how the start face lies, as in a
//! `JackRafterCut`: both are inner angles of the wood that stays, 90 degrees for a square face.
//! `Orientation start`: the lap lies towards the end of the part from there, `end`: towards its
//! start.
//!
//! `Mortise`: the middle of one short edge of its mouth is `(StartX, StartY)`. `Length` runs from
//! there in the direction `(cos a, sin a)` (`Angle` from the reference edge, counter-clockwise seen
//! from outside), `Width` is centred across it, `Depth` goes down, square to the mouth. The mouth
//! can be turned about that short edge: `Slope = 90 - turn`, a positive turn taking its far end
//! down. We write only turns that take it up, so that no wood is left above it; then the depth is
//! that of a tool that goes in along the pocket.

use frato_geom::{DVec2, DVec3};

use crate::bounds::{Bound, SAME, SKIN};
use crate::jack::Slant;
use crate::processing::{Fit, Processing};
use crate::side::Dims;
use crate::xml::Node;

/// The normal of an upright wall rises by no more than this, for the writer and the reader.
pub(crate) const UPRIGHT: f64 = 1e-6;

/// Open faces lie this far outside of the part, in millimetres.
pub(crate) const CLEAR: f64 = 10.0;

/// A box in part coordinates: a corner and three edge directions with their lengths.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Block {
    pub corner: DVec3,
    pub edges: [(DVec3, f64); 3],
}

impl Block {
    pub fn bounds(&self) -> Vec<Bound> {
        self.edges
            .iter()
            .flat_map(|(axis, size)| {
                [
                    Bound::new(*axis, self.corner),
                    Bound::new(-*axis, self.corner + *axis * *size),
                ]
            })
            .collect()
    }

    fn centre(&self) -> DVec3 {
        self.edges
            .iter()
            .fold(self.corner, |c, (axis, size)| c + *axis * (size / 2.0))
    }
}

/// A pocket that comes out at an edge or an end, but has a wall along the part: a lap that does not run across
/// the whole width. Its other walls stand square to the edge, because the manual does not say where the front of an
/// oblique one lies.
pub(crate) fn part_lap(dims: &Dims, faces: &[Bound], id: u8) -> Option<Fit> {
    let side = dims.side(id)?;
    let (_, width) = dims.side_size(id);
    let (mut front, mut back) = (None, None);
    let mut others = Vec::new();
    for face in faces {
        let seen = face.seen_from(&side);
        if seen.normal.y > SAME {
            front = Some(seen.level);
        } else if seen.normal.y < -SAME {
            back = Some(-seen.level);
        } else if seen.normal.x.abs() > SAME || seen.normal.z > SAME {
            others.push(*face);
        } else {
            return None;
        }
    }
    let walls = others
        .iter()
        .filter(|face| face.seen_from(&side).normal.x.abs() > SAME);
    if front.is_none() && back.is_none() || front.is_some() && back.is_some() && walls.count() > 1 {
        return None;
    }
    let from = front.unwrap_or(0.0);
    let span = Span {
        from,
        width: back.unwrap_or(width) - from,
        front: front.is_some(),
        back: back.is_some(),
    };
    lap_over(dims, &others, id, &span)
}

/// Where a lap lies across the side, and which of its two edges are walls.
struct Span {
    from: f64,
    width: f64,
    front: bool,
    back: bool,
}

/// `faces` are those that leave a trace in the part. None if a wall leans: the floor of a lap would lean with it.
pub(crate) fn lap(dims: &Dims, faces: &[Bound], id: u8) -> Option<Fit> {
    let all = Span {
        from: 0.0,
        width: dims.side_size(id).1,
        front: false,
        back: false,
    };
    lap_over(dims, faces, id, &all)
}

fn lap_over(dims: &Dims, faces: &[Bound], id: u8, span: &Span) -> Option<Fit> {
    let side = dims.side(id)?;
    let (length, width) = (dims.side_size(id).0, span.width);
    let mut depth = dims.thickness(id);
    let mut walls = Vec::new();
    for face in faces {
        let face = face.seen_from(&side);
        if face.normal.z > SAME {
            depth = depth.min(-face.level);
        } else {
            walls.push(face);
        }
    }
    let (first, run) = match walls.as_slice() {
        [] => (Bound::new(DVec3::X, DVec3::ZERO), length),
        [one] => {
            let corners = dims.corners(id);
            let reach = corners.iter().map(|c| one.inside(*c)).fold(0.0, f64::max);
            let upright = one.normal.truncate().length();
            (*one, reach / upright + CLEAR)
        }
        [a, b] if a.normal.dot(b.normal) < -SAME => {
            let first = if a.normal.x > 0.0 { a } else { b };
            (*first, -(a.level + b.level))
        }
        _ => return None,
    };
    if first.normal.z.abs() > UPRIGHT {
        return None;
    }
    let slant = Slant::of(first.normal)?;
    let start_x = first.level / first.normal.x;
    if start_x.abs() > 100_000.0 || run > 100_000.0 || width > 50_000.0 || depth > 50_000.0 {
        return None;
    }
    let processing = Processing::new("Lap", id)
        .word("Orientation", if slant.end { "start" } else { "end" })
        .number("StartX", start_x)
        .number("StartY", span.from)
        .number("Angle", slant.angle)
        .number("Inclination", 90.0)
        .number("Slope", 0.0)
        .number("Length", run)
        .number("Width", width)
        .number("Depth", depth)
        .flag("LeadAngleParallel", true)
        .flag("LeadInclinationParallel", true)
        .element(limits([true, true, span.front, span.back, true]));
    Some(Fit {
        deep: if span.front || span.back { depth } else { 0.0 },
        off: 0.0,
        processing,
    })
}

/// Which faces a pocket has: start, end, front, back and floor. It is always open at the top.
pub(crate) fn limits(faces: [bool; 5]) -> Node {
    let names = [
        "FaceLimitedStart",
        "FaceLimitedEnd",
        "FaceLimitedFront",
        "FaceLimitedBack",
        "FaceLimitedBottom",
    ];
    names.into_iter().zip(faces).fold(
        Node::new("MachiningLimits").attr("FaceLimitedTop", "no"),
        |node, (name, on)| node.attr(name, crate::xml::yes_no(on)),
    )
}

/// The box as a mortise that opens to the side `id`. None if its mouth does not lie in this side: other programs
/// refuse a mortise that begins outside of the part.
pub(crate) fn mortise(dims: &Dims, block: &Block, faces: &[Bound], id: u8) -> Option<Fit> {
    let side = dims.side(id)?;
    let faces: Vec<Bound> = faces.iter().map(|face| face.seen_from(&side)).collect();
    let centre = side.coords(block.centre());
    let edges = block.edges.map(|(axis, size)| (side.vector(axis), size));
    let level = |v: DVec3| v.z.abs() < 1e-6;
    let mut best: Option<Fit> = None;
    for (at, (axis, height)) in edges.iter().enumerate() {
        let down = if axis.z < 0.0 { *axis } else { -*axis };
        let closed = |f: &Bound| f.normal.dot(down) > SAME;
        if down.z > -0.1 || faces.iter().any(closed) {
            continue;
        }
        let mut others = edges
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != at)
            .map(|(_, e)| *e);
        let (Some(first), Some(second)) = (others.next(), others.next()) else {
            continue;
        };
        let ((mut along, length), (_, width)) = match (level(first.0), level(second.0)) {
            (true, true) if first.1 >= second.1 => (first, second),
            (true, true) | (true, false) => (second, first),
            (false, true) => (first, second),
            (false, false) => continue,
        };
        let square = level(along);
        // The mouth rises from its start; a flat one runs with the part, if it can.
        let turned = if square {
            along.x < -1e-9 || (along.x.abs() <= 1e-9 && along.y < 0.0)
        } else {
            along.z < 0.0
        };
        if turned {
            along = -along;
        }
        let edge = centre - along * (length / 2.0);
        let start = edge - down * (edge.z / down.z);
        let mut depth = (centre + down * (height / 2.0) - start).dot(down);
        if !faces.iter().any(|f| f.normal.dot(down) < -SAME) {
            let corners = dims.corners(id);
            let reach = corners.iter().map(|c| (*c - start).dot(down));
            let through = reach.fold(0.0, f64::max);
            depth = depth.min(if square { through } else { through + CLEAR });
        }
        let slope = if square {
            90.0
        } else {
            90.0 + along.z.clamp(-1.0, 1.0).asin().to_degrees()
        };
        let fits = length <= 50_000.0 && width <= 1000.0 && depth <= 1000.0;
        if !fits
            || depth < SKIN
            || start.x.abs() > 100_000.0
            || start.y.abs() > 50_000.0
            || slope > 179.9
        {
            continue;
        }
        let (reach_x, reach_y) = dims.side_size(id);
        let half = along.cross(down).normalize_or_zero() * (width / 2.0);
        let far = if square { along * length } else { DVec3::ZERO };
        let mouth = [
            start - half,
            start + half,
            start + far - half,
            start + far + half,
        ];
        let is_there = |p: &DVec3| {
            (-SKIN..=reach_x + SKIN).contains(&p.x) && (-SKIN..=reach_y + SKIN).contains(&p.y)
        };
        if !mouth.iter().all(is_there) {
            continue;
        }
        let off = 1.0 + down.z;
        if best.as_ref().is_some_and(|b| b.off <= off + 1e-9) {
            continue;
        }
        let flat = DVec2::new(along.x, along.y);
        let processing = Processing::new("Mortise", id)
            .number("StartX", start.x)
            .number("StartY", start.y)
            .number("StartDepth", 0.0)
            .number("Angle", flat.y.atan2(flat.x).to_degrees())
            .number("Inclination", 90.0)
            .number("Slope", slope)
            .flag("LengthLimitedTop", true)
            .flag("LengthLimitedBottom", true)
            .number("Length", length)
            .number("Width", width)
            .number("Depth", depth)
            .edges(0.0);
        best = Some(Fit {
            off,
            deep: 0.0,
            processing,
        });
    }
    best
}
