//! Finds gaps: whether pieces laid in a plane fill what they are meant to fill, all of it and nothing twice. The check
//! for clashes of the program sees only the last of these. Used by the tests of walls and of floors.

#![allow(dead_code)]

use frato_geom::DVec2;
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::{IntOverlayOptions, Overlay};
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::i_shape::int::shape::IntShape;

/// Steps per millimetre.
const STEPS: f64 = 1.0e4;
/// What is thinner is no gap, in millimetres: an end that is askew by less than half a millimetre is cut square.
const THIN: f64 = 0.2;

/// An outline and its holes, which run the other way round.
pub type Piece = Vec<Vec<DVec2>>;

fn shapes(pieces: &[Piece]) -> Vec<IntShape<i64>> {
    let point = |p: &DVec2| {
        let steps = (*p * STEPS).round();
        IntPoint::new(steps.x as i64, steps.y as i64)
    };
    let ring = |ring: &Vec<DVec2>| ring.iter().map(point).collect();
    let pieces = pieces.iter().map(|piece| piece.iter().map(ring).collect());
    pieces.collect()
}

/// `first` and `second` put together by a rule, without what is only rounding.
fn combined(first: &[Piece], second: &[Piece], rule: OverlayRule) -> Vec<Piece> {
    let (first, second) = (shapes(first), shapes(second));
    let options = IntOverlayOptions::ogc();
    let mut overlay =
        Overlay::from_subj_and_clip_custom(&first, &second, options, Default::default());
    let found = overlay.overlay(rule, FillRule::Positive).into_iter();
    let found = found.map(|shape| -> Piece {
        let back = |p: &IntPoint<i64>| DVec2::new(p.x as f64, p.y as f64) / STEPS;
        shape
            .iter()
            .map(|ring| ring.iter().map(back).collect())
            .collect()
    });
    found.filter(|piece| !is_dust(piece)).collect()
}

fn is_dust(piece: &Piece) -> bool {
    let around: f64 = piece
        .iter()
        .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
        .map(|(a, b)| a.distance(*b))
        .sum();
    area(piece) < THIN * around / 2.0
}

/// The pieces as one, without what lies there twice.
pub fn united(pieces: &[Piece]) -> Vec<Piece> {
    combined(pieces, &[], OverlayRule::Subject)
}

pub fn area(piece: &Piece) -> f64 {
    let rings = piece.iter().map(|ring| {
        let nexts = ring.iter().zip(ring.iter().cycle().skip(1));
        nexts.map(|(a, b)| a.perp_dot(*b)).sum::<f64>() / 2.0
    });
    rings.sum()
}

pub fn without(pieces: &[Piece], others: &[Piece]) -> Vec<Piece> {
    combined(pieces, others, OverlayRule::Difference)
}

pub fn within(pieces: &[Piece], others: &[Piece]) -> Vec<Piece> {
    combined(pieces, others, OverlayRule::Intersect)
}

/// A box from corner to corner.
pub fn rectangle(low: DVec2, high: DVec2) -> Piece {
    let corners = [
        (low.x, low.y),
        (high.x, low.y),
        (high.x, high.y),
        (low.x, high.y),
    ];
    vec![corners.map(DVec2::from).to_vec()]
}

/// The outline, turned anticlockwise if it is not.
pub fn outline(mut ring: Vec<DVec2>) -> Piece {
    if area(&vec![ring.clone()]) < 0.0 {
        ring.reverse();
    }
    vec![ring]
}

/// Where pieces lie, for a message.
pub fn places(pieces: &[Piece]) -> Vec<[f64; 4]> {
    let tenth = |value: f64| (value * 10.0).round() / 10.0;
    let boxes = pieces.iter().map(|piece| {
        let points = piece.iter().flatten();
        let start = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        let (low, high) = points.fold(start, |(low, high), p| (low.min(*p), high.max(*p)));
        [low.x, low.y, high.x, high.y].map(tenth)
    });
    boxes.collect()
}

/// What is wrong with pieces that should fill `wanted` exactly once: gaps, what lies beside it, and what lies on
/// another one. Empty if nothing is.
pub fn faults(pieces: &[(String, Piece)], wanted: &[Piece]) -> Vec<String> {
    let all: Vec<Piece> = pieces.iter().map(|(_, piece)| piece.clone()).collect();
    let mut out = Vec::new();
    let gaps = without(wanted, &all);
    if !gaps.is_empty() {
        out.push(format!("gaps at {:?}", places(&gaps)));
    }
    let beyond = without(&all, wanted);
    if !beyond.is_empty() {
        out.push(format!("beyond it at {:?}", places(&beyond)));
    }
    let sum: f64 = all.iter().map(area).sum();
    let once: f64 = united(&all).iter().map(area).sum();
    if sum - once > 1.0 {
        for (index, (one, piece)) in pieces.iter().enumerate() {
            for (other, there) in pieces.iter().skip(index + 1) {
                let twice = within(std::slice::from_ref(piece), std::slice::from_ref(there));
                if !twice.is_empty() {
                    out.push(format!("{one} and {other} both at {:?}", places(&twice)));
                }
            }
        }
    }
    out
}

/// A closed line moved outwards, each side by its own distance, to where the moved sides meet.
pub fn moved_out(corners: &[DVec2], by: &[f64]) -> Vec<DVec2> {
    let count = corners.len();
    let side = |index: usize| {
        let index = index % count;
        let (from, to) = (corners[index], corners[(index + 1) % count]);
        let along = (to - from).normalize();
        // Out of an outline that runs anticlockwise.
        (from - along.perp() * by[index], along)
    };
    let corner = |index: usize| {
        let ((a, along), (b, next)) = (side(index + count - 1), side(index));
        // Two sides in one line.
        if along.perp_dot(next).abs() < 1.0e-9 {
            return b;
        }
        a + along * ((b - a).perp_dot(next) / along.perp_dot(next))
    };
    (0..count).map(corner).collect()
}
