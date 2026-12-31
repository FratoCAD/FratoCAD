//! What the faces of a cut are called: by the way that they look in the frame of the timber, never by how the body that is
//! taken away is built. The words are described in `docs/specs/part-sheets.md`.

use std::collections::BTreeMap;

use frato_geom::{Aabb, DVec3, Plane, Shape};

use crate::row::{Blank, OnCurve, SAME, ShapeFace, faces_of};
use crate::things::ranks;

/// A face that leans less than this to a side does not look there.
const LEANS: f64 = 1e-3;
/// Less than this in the wood, in square millimetres, is no face.
const LEAST_WOOD: f64 = 1.0;
/// Two faces are parallel if each part of their directions differs by less.
const SAME_SLOPE: f64 = 1e-4;
/// Two faces that look the same way are apart by more than that.
const SAME_WAY: f64 = 1e-9;

/// A face of a body that is taken away.
#[derive(Debug, Clone)]
pub(crate) struct CutFace {
    /// Out of that body and into the wood.
    pub(crate) plane: Plane,
    /// The way that the face of the wood looks there, in words.
    pub(crate) words: String,
    /// Whether it reaches the wood, and not only lies beside it.
    pub(crate) is_in_wood: bool,
}

/// To which sides a face looks: along the timber, across it and up.
type Ways = [i8; 3];

fn ways(plane: &Plane) -> Ways {
    shares(-plane.normal())
}

fn shares(looks: DVec3) -> Ways {
    looks.to_array().map(|share| match share {
        share if share > LEANS => 1,
        share if share < -LEANS => -1,
        _ => 0,
    })
}

impl CutFace {
    /// Would this very word still single out the face if the wood reached every side
    /// of the tool? A short axial word must also exclude *differently* sloping rivals.
    /// The directions point into the loss, before clipping and adding closing faces.
    pub(crate) fn unique(&self, directions: &[DVec3]) -> bool {
        let own = ways(&self.plane);
        let short = matches!(self.words.as_str(), "to-start" | "to-end");
        let alike = |other: Ways| match (own, other) {
            ([a, ..], [b, ..]) if short => a == b,
            _ => own == other,
        };
        self.is_in_wood
            && !self.words.ends_with("-round")
            && !self.words.contains(|c: char| c.is_ascii_digit())
            && directions.iter().filter(|way| alike(shares(**way))).count() == 1
    }
}

/// The words of the sides of a timber, towards the low and the high end of each axis.
pub(crate) fn sides_of(is_panel: bool) -> [[&'static str; 2]; 3] {
    if is_panel {
        [["start", "end"], ["low", "high"], ["reverse", "face"]]
    } else {
        [["start", "end"], ["front", "back"], ["under", "top"]]
    }
}

fn words(ways: Ways, is_panel: bool) -> Vec<&'static str> {
    let sides = sides_of(is_panel).into_iter().zip(ways);
    let words = sides.filter_map(|([low, high], way)| match way {
        0 => None,
        way => Some(if way < 0 { low } else { high }),
    });
    words.collect()
}

/// The faces of a removed body with their words, in the order of [`shape_faces`](crate::row::shape_faces).
pub(crate) fn cut_faces(shape: &Shape, blank: &Blank) -> Vec<CutFace> {
    let is_panel = matches!(blank, Blank::Panel { .. });
    let bounds = blank.bounds();
    let curve = OnCurve::of(shape);
    let faces: Vec<(ShapeFace, bool, bool)> = faces_of(shape)
        .into_iter()
        .map(|face| {
            let is_in_wood = in_wood(&face, &bounds) > LEAST_WOOD;
            let is_stroke = curve
                .as_ref()
                .is_some_and(|curve| face.side.iter().any(|end| curve.has(*end)));
            (face, is_in_wood, is_stroke)
        })
        .collect();
    // Along the timber the way says enough, unless there are several such faces.
    let first = |ways: Ways| match ways {
        [0, ..] => ways,
        [along, ..] => [along, 0, 0],
    };
    let mut like: BTreeMap<Ways, Vec<Plane>> = BTreeMap::new();
    for (face, is_in_wood, is_stroke) in &faces {
        if *is_in_wood && !is_stroke {
            let ways = ways(&face.plane);
            like.entry(first(ways)).or_default().push(face.plane);
        }
    }
    for planes in like.values_mut() {
        *planes = in_order(planes, &bounds);
        planes.dedup_by(|a, b| is_same(a, b));
    }
    let called = |plane: &Plane, is_stroke: bool| {
        let ways = ways(plane);
        let whole = || format!("to-{}", words(ways, is_panel).join("-"));
        if is_stroke {
            return format!("{}-round", whole());
        }
        let short = first(ways);
        let rivals = like.get(&short).map_or(&[][..], Vec::as_slice);
        if !rivals.iter().any(|own| !is_same(own, plane)) {
            return format!("to-{}", words(short, is_panel).join("-"));
        }
        // The short word stands for a face that is the only one of its kind, so nothing by hand goes over to another one
        // when that comes or goes.
        let whole = match ways {
            [_, 0, 0] => format!("{}-straight", whole()),
            _ => whole(),
        };
        let alike = rivals.iter().filter(|own| self::ways(own) == ways);
        let alike: Vec<&Plane> = alike.collect();
        match alike.iter().position(|own| is_same(own, plane)) {
            Some(at) if alike.len() > 1 => format!("{whole}-{}of{}", at + 1, alike.len()),
            _ => whole,
        }
    };
    let named = faces.iter().map(|(face, is_in_wood, is_stroke)| CutFace {
        plane: face.plane,
        words: called(&face.plane, *is_stroke),
        is_in_wood: *is_in_wood,
    });
    named.collect()
}

/// Faces that look the same way, those that look most along the timber first. Only parallel ones go by their place: others cross
/// each other somewhere, and which one comes first there would depend on how large the timber is.
fn in_order(planes: &[Plane], bounds: &Aabb) -> Vec<Plane> {
    let steps = |of: fn(DVec3) -> f64| {
        let slopes: Vec<f64> = planes.iter().map(|own| of(-own.normal())).collect();
        ranks(&slopes, SAME_SLOPE)
    };
    let (along, across, up) = (steps(|to| -to.x.abs()), steps(|to| to.y), steps(|to| to.z));
    let slopes = along.into_iter().zip(across).zip(up);
    let mut all: Vec<_> = slopes.zip(planes).collect();
    all.sort_by(|(a, one), (b, other)| {
        let places = place(one, bounds).total_cmp(&place(other, bounds));
        a.cmp(b).then(places)
    });
    all.into_iter().map(|(_, plane)| *plane).collect()
}

/// Where a face lies among those that are parallel to it: along the timber if it leans that way, else across it.
fn place(plane: &Plane, bounds: &Aabb) -> f64 {
    let normal = plane.normal();
    let middle = (bounds.min + bounds.max) / 2.0;
    let away = plane.signed_distance(middle);
    if normal.x.abs() > LEANS {
        -away / normal.x
    } else {
        away
    }
}

pub(crate) fn is_same(a: &Plane, b: &Plane) -> bool {
    a.normal().dot(b.normal()) > 1.0 - SAME_WAY && a.signed_distance(b.origin()).abs() < SAME
}

/// How much of a face lies within the uncut timber, not counting what lies in its surface.
fn in_wood(face: &ShapeFace, bounds: &Aabb) -> f64 {
    let (low, high) = (bounds.min + SAME, bounds.max - SAME);
    let mut left = if face.outline.is_empty() {
        // Of a face that is no polygon only the plane counts.
        let normal = face.plane.normal();
        let middle = (low + high) / 2.0;
        let middle = middle - normal * face.plane.signed_distance(middle);
        let (a, b) = normal.any_orthonormal_pair();
        let size = (high - low).length();
        [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
            .map(|(u, v)| middle + (a * u + b * v) * size)
            .to_vec()
    } else {
        face.outline.clone()
    };
    for (axis, low, high) in [
        (DVec3::X, low.x, high.x),
        (DVec3::Y, low.y, high.y),
        (DVec3::Z, low.z, high.z),
    ] {
        left = clipped(&left, |at| at.dot(axis) - low);
        left = clipped(&left, |at| high - at.dot(axis));
    }
    let Some(first) = left.first().copied() else {
        return 0.0;
    };
    let pairs = left.iter().zip(left.iter().skip(1));
    let area = pairs.map(|(a, b)| (*a - first).cross(*b - first));
    area.sum::<DVec3>().length() / 2.0
}

/// What is left of a polygon where `inside` is not negative.
fn clipped(polygon: &[DVec3], inside: impl Fn(DVec3) -> f64) -> Vec<DVec3> {
    let mut left = Vec::with_capacity(polygon.len() + 1);
    let next = polygon.iter().cycle().skip(1);
    for (a, b) in polygon.iter().zip(next) {
        let (of_a, of_b) = (inside(*a), inside(*b));
        if of_a >= 0.0 {
            left.push(*a);
        }
        if (of_a >= 0.0) != (of_b >= 0.0) {
            left.push(a.lerp(*b, of_a / (of_a - of_b)));
        }
    }
    left
}
