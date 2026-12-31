//! What is told of a mortise with a level floor whose ends are not square to the face it opens to.

use frato_geom::{DVec2, DVec3, Plane};

use crate::row::SAME;
use crate::sheet::Language;
use crate::words::{Words, number};

/// Directions that agree this well are the same.
const EVEN: f64 = 1e-6;
/// An angle that shows as none on the sheet, in degrees.
const NO_ANGLE: f64 = 0.05;

/// A mortise seen from its side: two walls across the face, two ends and a level floor.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Level {
    /// The angles of both ends to the face in degrees, the smaller one first. 90 goes straight down.
    ends: [f64; 2],
    pub(crate) depth: f64,
    /// The length of the floor.
    floor: f64,
}

impl Level {
    /// `None` if both ends are square to the face, and for whatever is no such mortise.
    pub(crate) fn of(planes: &[Plane], toward: DVec3, face: f64) -> Option<Self> {
        let mut own: Vec<Plane> = Vec::new();
        for plane in planes {
            let is_known = |other: &Plane| {
                (other.normal() - plane.normal()).length() < EVEN
                    && plane.signed_distance(other.origin()).abs() < SAME
            };
            if !own.iter().any(is_known) {
                own.push(*plane);
            }
        }
        // The walls: two of the six stand straight on the face, and all others run along them.
        let wall = own.iter().find_map(|plane| {
            let across = plane.normal();
            let others = own.iter().filter(|p| p.normal().dot(across).abs() < EVEN);
            (across.dot(toward).abs() < EVEN && own.len() == 6 && others.count() == 4)
                .then_some(across)
        })?;
        let walls: Vec<&Plane> = own
            .iter()
            .filter(|plane| plane.normal().dot(wall).abs() > EVEN)
            .collect();
        let [one, other] = walls.as_slice() else {
            return None;
        };
        if one.normal().dot(other.normal()) > EVEN - 1.0 {
            return None;
        }
        let width = one.signed_distance(other.origin()).abs();

        // From the side: `x` along the face, `y` the depth.
        let along = toward.cross(wall).normalize_or_zero();
        let mut sides: Vec<(DVec2, f64)> = own
            .iter()
            .filter(|plane| plane.normal().dot(wall).abs() < EVEN)
            .map(|plane| {
                let normal = plane.normal();
                let flat = DVec2::new(normal.dot(along), -normal.dot(toward));
                (flat, normal.dot(plane.origin()) + flat.y * face)
            })
            .collect();
        sides.sort_by(|a, b| a.0.to_angle().total_cmp(&b.0.to_angle()));
        let [a, b, c, d] = sides.as_slice() else {
            return None;
        };
        let corners = [meet(d, a)?, meet(a, b)?, meet(b, c)?, meet(c, d)?];
        let edges: Vec<[DVec2; 2]> = corners
            .into_iter()
            .zip(corners.into_iter().cycle().skip(1))
            .map(|(from, to)| [from, to])
            .collect();
        // The mouth lies farthest outside, the floor is opposite.
        let deepest = |edge: &[DVec2; 2]| edge[0].y.max(edge[1].y);
        let mouth = (0..4).min_by(|a, b| {
            let of = |index: &usize| edges.get(*index).map_or(f64::MAX, deepest);
            of(a).total_cmp(&of(b))
        })?;
        if deepest(edges.get(mouth)?) > SAME {
            return None;
        }
        let angle = |index: usize| {
            let edge = edges.get((mouth + index) % 4)?;
            let way = edge[1] - edge[0];
            Some(way.y.abs().atan2(way.x.abs()).to_degrees())
        };
        let mut ends = [angle(1)?, angle(3)?];
        ends.sort_by(f64::total_cmp);
        let slope = angle(2)?;
        if ends[0] > 90.0 - NO_ANGLE || slope > NO_ANGLE {
            return None;
        }
        let [from, to] = *edges.get((mouth + 2) % 4)?;
        let depth = from.y.max(to.y);
        // Ends are those across the long side.
        let at_face = |index: usize| {
            let [from, to] = edges.get((mouth + index) % 4)?;
            Some(from.x + (to.x - from.x) * from.y / (from.y - to.y))
        };
        let is_long = (at_face(1)? - at_face(3)?).abs() >= width - SAME;
        (depth > SAME && is_long).then_some(Self {
            ends,
            depth,
            floor: from.distance(to),
        })
    }

    pub(crate) fn text(&self, words: &Words, language: Language) -> String {
        let show = |value: f64| number(value, 1, language);
        let [first, second] = self.ends.map(show);
        let ends = if first == second {
            format!("{} {first}°", words.ends)
        } else {
            format!("{} {first}° {} {second}°", words.ends, words.and)
        };
        words
            .level_floor
            .replace("{length}", &show(self.floor))
            .replace(
                "{rest}",
                &format!("{} {}, {ends}", show(self.depth), words.deep),
            )
    }
}

/// Where two lines, each with its normal and its distance, meet.
fn meet(a: &(DVec2, f64), b: &(DVec2, f64)) -> Option<DVec2> {
    let turn = a.0.perp_dot(b.0);
    // Neighbours around a closed shape turn the same way.
    (turn > EVEN).then(|| DVec2::new(a.1 * b.0.y - b.1 * a.0.y, b.1 * a.0.x - a.1 * b.0.x) / turn)
}
