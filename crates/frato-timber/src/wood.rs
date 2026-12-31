//! The wood of an element as a convex body, and what a cut takes from it: enough to tell which timber or which piece
//! of one a joint reaches, without a solid.

use frato_geom::{Convex, Cut, DVec3, Frame, Plane, Shape};

use crate::element::{Element, Kind};
use crate::recess::RecessSide;

/// Less than this is no cut but the rounding of its place (mm3).
pub const NOTHING: f64 = 1.0;
/// Flat sides that stand for a round tool. They lie inside it, by less than a hundredth of its radius.
const ROUND: u32 = 24;

/// The box around an element as drawn, in its own frame: its lowest and its highest corner.
fn extent(element: &Element) -> (DVec3, DVec3) {
    match &element.kind {
        Kind::Beam { section, length } => (
            DVec3::ZERO,
            DVec3::new(*length, section.width(), section.height()),
        ),
        Kind::Panel { outline, thickness } => {
            let flat = outline.outer().iter().map(|corner| corner.extend(0.0));
            let start = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
            let (low, high) = flat.fold(start, |(l, h), c| (l.min(c), h.max(c)));
            (low, high + DVec3::Z * *thickness)
        }
        Kind::Body(body) => (DVec3::ZERO, body.size()),
    }
}

/// The wood of an element as drawn, in its own frame.
pub fn wood(element: &Element) -> Option<Convex> {
    let (low, high) = extent(element);
    Convex::block(low, high)
}

/// The wood of an element between two places along its X axis, in its own frame.
pub fn wood_between(element: &Element, from: f64, to: f64) -> Option<Convex> {
    let (low, high) = extent(element);
    Convex::block(
        DVec3::new(from, low.y, low.z),
        DVec3::new(to, high.y, high.z),
    )
}

/// The box between two corners in a frame, as planes that look into it.
fn box_sides(frame: &Frame, low: DVec3, high: DVec3) -> Vec<RecessSide> {
    let (from, to) = (frame.point_to_world(low), frame.point_to_world(high));
    [frame.x(), frame.y(), frame.z()]
        .into_iter()
        .flat_map(|axis| [(from, axis), (to, -axis)])
        .map(|(point, away)| RecessSide { point, away })
        .collect()
}

/// The planes a tool lies between, all looking into it, and whether they are the tool itself or only stand
/// for it.
pub fn sides(shape: &Shape) -> (Vec<RecessSide>, bool) {
    let frame = shape.frame();
    let ends = |height: f64| {
        let top = frame.origin() + frame.z() * height;
        [(frame.origin(), frame.z()), (top, -frame.z())]
            .map(|(point, away)| RecessSide { point, away })
    };
    match shape {
        Shape::Block { frame, size } => (box_sides(frame, DVec3::ZERO, *size), true),
        Shape::Prism { region, height, .. } => {
            let outer = region.outer();
            let onwards = outer.iter().cycle().skip(1);
            let edges = outer
                .iter()
                .zip(onwards)
                .map(|(a, b)| (*a, (*b - *a).perp()));
            let edges: Vec<_> = edges.collect();
            let is_hollow = edges.iter().any(|(point, away)| {
                let mut corners = outer.iter();
                corners.any(|corner| (*corner - *point).dot(*away) < -1e-6 * away.length())
            });
            if is_hollow {
                let start = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
                let flat = outer.iter().map(|corner| corner.extend(0.0));
                let (low, high) = flat.fold(start, |(l, h), c| (l.min(c), h.max(c)));
                return (box_sides(frame, low, high + DVec3::Z * *height), false);
            }
            let around = edges.into_iter().map(|(point, away)| RecessSide {
                point: frame.point_to_world(point.extend(0.0)),
                away: frame.vector_to_world(away.extend(0.0)),
            });
            let all = around.chain(ends(*height)).collect();
            (all, region.holes().is_empty())
        }
        Shape::Cylinder { radius, height, .. } => {
            let around = (0..ROUND).map(|at| {
                let turn = std::f64::consts::TAU * f64::from(at) / f64::from(ROUND);
                let out = frame.x() * turn.cos() + frame.y() * turn.sin();
                let flat = radius * (std::f64::consts::PI / f64::from(ROUND)).cos();
                RecessSide {
                    point: frame.origin() + out * flat,
                    away: -out,
                }
            });
            (around.chain(ends(*height)).collect(), false)
        }
        Shape::Body { frame, brep } => {
            let around = brep
                .bounds()
                .map(|bounds| (bounds.min, bounds.min + bounds.size()));
            let (low, high) = around.unwrap_or_default();
            (box_sides(frame, low, high), false)
        }
    }
}

/// What a cut takes from this wood; nothing if it is less than a splinter.
pub fn taken(cut: &Cut, wood: &Convex) -> Option<Convex> {
    let gone = match cut {
        Cut::Trim(plane) => wood.in_front(plane),
        Cut::Remove(shape) => sides(shape).0.iter().try_fold(wood.clone(), |wood, side| {
            wood.in_front(&Plane::new(side.point, side.away).ok()?)
        }),
    };
    gone.filter(|gone| gone.volume() > NOTHING)
}

/// Whether two elements as drawn share wood, one of them larger by `clearance`.
pub fn meets(host: &Element, guest: &Element, clearance: f64) -> bool {
    wood(host).is_some_and(|wood| shares_within(host, wood, guest, clearance))
}

/// Whether some of this wood, given in the frame of `host`, lies in the other element as drawn.
pub(crate) fn shares(host: &Element, wood: &Convex, guest: &Element) -> bool {
    shares_within(host, wood.clone(), guest, 0.0)
}

fn shares_within(host: &Element, wood: Convex, guest: &Element, clearance: f64) -> bool {
    shared_within(host, wood, guest, clearance).is_some_and(|shared| shared.volume() > NOTHING)
}

/// The common wood, in the frame of the first timber.
pub(crate) fn shared_within(
    host: &Element,
    wood: Convex,
    guest: &Element,
    clearance: f64,
) -> Option<Convex> {
    let (low, high) = extent(guest);
    let more = DVec3::splat(clearance);
    let corners = box_sides(&guest.frame, low - more, high + more);
    corners.iter().try_fold(wood, |wood, side| {
        let point = host.frame.point_to_local(side.point);
        wood.in_front(&Plane::new(point, host.frame.vector_to_local(side.away)).ok()?)
    })
}
