//! A cut as the flat faces around it, and which of these faces meet the wood.
//!
//! The model cuts with tools that reach beyond the part, so a tool has more faces than the cut it
//! leaves. Only the faces that leave a trace in the blank say which processing it is: with two
//! the tool of a birdsmouth and that of a lap look alike, whatever tool made them and however the
//! part lies.

use frato_geom::{DVec2, DVec3, Region, Shape};

use crate::boxes::Block;
use crate::reason::Reason;
use crate::side::{Dims, RefSide};

/// Less wood than this between a tool and a face of the part is no wood, in millimetres.
pub(crate) const SKIN: f64 = 0.01;
/// Two directions with at least this cosine between them are the same (0.01 mm in 200 mm).
pub(crate) const SAME: f64 = 1.0 - 1e-9;
/// Three planes whose normals span less than this do not meet in a point worth looking at.
const FLAT: f64 = 1e-7;
/// A tool with more corners or notches than this is no joint.
const MAX_CORNERS: usize = 32;
const MAX_PIECES: usize = 8;

/// A flat face of a cut. What goes lies where `normal . p >= level`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bound {
    pub normal: DVec3,
    pub level: f64,
}

impl Bound {
    pub fn new(normal: DVec3, point: DVec3) -> Self {
        Self {
            normal,
            level: normal.dot(point),
        }
    }

    /// How far a point lies inside the cut, as far as this face is concerned.
    pub fn inside(&self, point: DVec3) -> f64 {
        self.normal.dot(point) - self.level
    }

    pub fn seen_from(&self, side: &RefSide) -> Self {
        Self {
            normal: side.vector(self.normal),
            level: self.level - self.normal.dot(side.o),
        }
    }
}

/// A convex part of a cut, in part coordinates.
pub(crate) struct Piece {
    pub bounds: Vec<Bound>,
    /// The same as a box, if it is one.
    pub block: Option<Block>,
}

/// The convex parts of a tool.
pub(crate) fn pieces(shape: &Shape) -> Result<Vec<Piece>, Reason> {
    match shape {
        Shape::Block { frame, size } => {
            let block = Block {
                corner: frame.origin(),
                edges: [
                    (frame.x(), size.x),
                    (frame.y(), size.y),
                    (frame.z(), size.z),
                ],
            };
            Ok(vec![Piece {
                bounds: block.bounds(),
                block: Some(block),
            }])
        }
        Shape::Prism {
            frame,
            region,
            height,
        } => {
            let origin = frame.origin();
            let lift = |v: DVec2| frame.x() * v.x + frame.y() * v.y;
            let caps = [
                Bound::new(frame.z(), origin),
                Bound::new(-frame.z(), origin + frame.z() * *height),
            ];
            let parts = convex_parts(region).ok_or(Reason::Shape)?;
            Ok(parts
                .iter()
                .map(|corners| {
                    let walls = edges(corners).map(|(a, b)| {
                        let along = (b - a).normalize_or_zero();
                        Bound::new(lift(along.perp()), origin + lift(a))
                    });
                    Piece {
                        bounds: walls.chain(caps).collect(),
                        block: rectangle(corners).map(|(corner, first, second)| Block {
                            corner: origin + lift(corner),
                            edges: [
                                (lift(first).normalize_or_zero(), first.length()),
                                (lift(second).normalize_or_zero(), second.length()),
                                (frame.z(), *height),
                            ],
                        }),
                    }
                })
                .collect())
        }
        Shape::Cylinder { .. } | Shape::Body { .. } => Err(Reason::Shape),
    }
}

/// The faces of a cut that leave a trace in the part. `None` if it takes nothing.
pub(crate) fn traces(dims: &Dims, bounds: &[Bound]) -> Option<Vec<Bound>> {
    let blank = dims.bounds();
    let mut left = bounds.to_vec();
    let all: Vec<Bound> = left.iter().chain(&blank).copied().collect();
    let whole = corners(&all);
    let thick = |b: &Bound| whole.iter().any(|c| b.inside(*c) > SKIN);
    if !all.iter().all(thick) {
        return None;
    }
    let mut at = 0;
    while at < left.len() {
        let face = left.remove(at);
        let others: Vec<Bound> = left.iter().chain(&blank).copied().collect();
        if corners(&others).iter().any(|c| face.inside(*c) < -SKIN) {
            left.insert(at, face);
            at += 1;
        }
    }
    Some(left)
}

/// The corners of the body that the faces enclose.
fn corners(faces: &[Bound]) -> Vec<DVec3> {
    let mut found = Vec::new();
    for (i, a) in faces.iter().enumerate() {
        for (j, b) in faces.iter().enumerate().skip(i + 1) {
            let line = a.normal.cross(b.normal);
            for c in faces.iter().skip(j + 1) {
                let det = line.dot(c.normal);
                if det.abs() < FLAT {
                    continue;
                }
                let point = (b.normal.cross(c.normal) * a.level
                    + c.normal.cross(a.normal) * b.level
                    + line * c.level)
                    / det;
                if faces.iter().all(|f| f.inside(point) >= -1e-6) {
                    found.push(point);
                }
            }
        }
    }
    found
}

fn edges(corners: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> + Clone + '_ {
    let next = corners.iter().copied().cycle().skip(1);
    corners.iter().copied().zip(next)
}

fn area(corners: &[DVec2]) -> f64 {
    edges(corners).map(|(a, b)| a.perp_dot(b)).sum::<f64>() / 2.0
}

/// The corner and the two edges that start there, if the corners are those of a rectangle.
fn rectangle(corners: &[DVec2]) -> Option<(DVec2, DVec2, DVec2)> {
    let [p0, p1, p2, p3] = corners else {
        return None;
    };
    let (first, second) = (*p1 - *p0, *p3 - *p0);
    let square = first.dot(second).abs() <= 1e-9 * first.length() * second.length();
    let closed = (*p2 - (*p0 + first + second)).length() <= 1e-6;
    (square && closed).then_some((*p0, first, second))
}

/// Cuts an outline at its inner corners until every part is convex. A hooked splice becomes two
/// boxes this way.
fn convex_parts(region: &Region) -> Option<Vec<Vec<DVec2>>> {
    if !region.holes().is_empty() || region.outer().len() > MAX_CORNERS {
        return None;
    }
    let mut open = vec![region.outer().to_vec()];
    let mut done: Vec<Vec<DVec2>> = Vec::new();
    while let Some(outline) = open.pop() {
        if open.len() + done.len() >= MAX_PIECES {
            return None;
        }
        let mut inner = None;
        let next = edges(&outline).cycle().skip(1);
        for ((a, b), (_, c)) in edges(&outline).zip(next) {
            let (before, after) = (b - a, c - b);
            let turn = before.perp_dot(after);
            let straight = 1e-9 * before.length() * after.length();
            if turn < -straight && inner.is_none() {
                inner = Some((b, before.normalize_or_zero()));
            }
        }
        let Some((corner, along)) = inner else {
            done.push(outline);
            continue;
        };
        for side in [1.0, -1.0] {
            let part = tidy(clip(&outline, |p| side * along.perp_dot(p - corner)));
            if part.len() >= 3 {
                open.push(part);
            }
        }
    }
    let sum: f64 = done.iter().map(|part| area(part)).sum();
    let same = (sum - region.area()).abs() <= 1e-6 * region.area();
    same.then_some(done)
}

/// Without the corners at which the outline does not turn, or folds back on itself.
fn tidy(mut outline: Vec<DVec2>) -> Vec<DVec2> {
    let idle = |outline: &[DVec2]| {
        let next = edges(outline).cycle().skip(1);
        let mut turns = edges(outline).zip(next).enumerate();
        let found = turns.find(|(_, ((a, b), (_, c)))| {
            let (before, after) = (*b - *a, *c - *b);
            before.perp_dot(after).abs() <= 1e-9 * before.length() * after.length()
        });
        found.map(|(at, _)| (at + 1) % outline.len())
    };
    while outline.len() >= 3
        && let Some(at) = idle(&outline)
    {
        outline.remove(at);
    }
    outline
}

/// The part of an outline where `keep` is not negative.
fn clip(outline: &[DVec2], keep: impl Fn(DVec2) -> f64) -> Vec<DVec2> {
    let mut out: Vec<DVec2> = Vec::new();
    for (a, b) in edges(outline) {
        let level = |p| {
            let level = keep(p);
            if level.abs() < 1e-9 { 0.0 } else { level }
        };
        let (from, to) = (level(a), level(b));
        if from >= 0.0 {
            out.push(a);
        }
        if from * to < 0.0 {
            out.push(a + (b - a) * (from / (from - to)));
        }
    }
    out.dedup_by(|a, b| a.distance(*b) < 1e-9);
    out
}
