//! Walls that stand in each other and are not cut, because their feet are too far apart for a corner or a tee.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use frato_geom::{DVec2, DVec3};

use crate::build::{edge_of, foot_of, footprint};
use crate::edge::{area, clip, extent};
use crate::error::Result;
use crate::junction::reaches;
use crate::level::{LEAST, at_junction, foot_at, is_one_level};
use crate::model::{Wall, WallId, WallSet};
use crate::place::WallGeo;

/// An end of a wall that stands in another wall.
#[derive(Debug, Clone, PartialEq)]
pub struct Overlap {
    pub wall: WallId,
    pub host: WallId,
    pub at_start: bool,
    /// How far, along the wall.
    pub by: f64,
    /// Where this end has to be to stand at the face of the other wall, clear of it at any height.
    pub end: DVec2,
    /// The foot of the other wall there. None if the wall may be refused on it: at a slant, here or at its other junctions,
    /// a finish takes only a wall that covers it from bottom to top.
    pub foot: Option<f64>,
    /// How much higher the foot of the other wall is.
    pub lower: f64,
}

/// The pairs of walls that stand in each other uncut, though they would meet if their feet were at one height. Of two ends
/// it is the one that has less to go, of two alike that of the wall drawn later.
pub fn overlaps(sets: &[&WallSet]) -> Result<Vec<Overlap>> {
    let walls = || {
        sets.iter()
            .flat_map(|set| set.walls.iter().map(|wall| (wall, set.junction_tolerance)))
    };
    let (mut ends, mut bound) = (Vec::new(), BTreeSet::new());
    for ((wall, a), (host, b)) in walls().flat_map(|a| walls().map(move |b| (a, b))) {
        let apart = at_junction(a.max(b));
        for (at_start, end) in [(true, wall.start), (false, wall.end)] {
            if !reaches(wall, end, host, apart) {
                continue;
            }
            let [along, across] = [wall, host].map(|own| (own.end - own.start).normalize_or_zero());
            if along.dot(across).abs() > 1e-9 && host.layers.len() > 1 {
                bound.extend([wall.id, host.id]);
            }
            if !is_one_level(wall, host, end, apart) {
                ends.push((wall, host, at_start, end));
            }
        }
    }
    let mut parts = BTreeMap::new();
    for set in sets.iter().filter(|_| !ends.is_empty()) {
        for (wall, (id, layers)) in set.walls.iter().zip(footprint(set)?) {
            parts.insert(id, parts_of(wall, &layers)?);
        }
    }
    let mut found = Vec::new();
    for (wall, host, at_start, at) in ends {
        let [own, other] = [wall, host].map(|wall| parts.get(&wall.id).into_iter().flatten());
        let both = own.flat_map(|a| other.clone().map(move |b| shared(a, b)));
        let (grounds, common): (Vec<_>, Vec<_>) = both.unzip();
        let along = (wall.end - wall.start).normalize_or_zero();
        let (from, to) = extent(&common.concat(), along);
        let (first, last) = extent(&grounds.concat(), along);
        let way = if at_start { last } else { first } - at.dot(along);
        if to - from > LEAST && way.abs() < wall.length() {
            let foot = foot_at(host, at);
            let own = Overlap {
                wall: wall.id,
                host: host.id,
                at_start,
                by: to - from,
                end: at + along * way,
                foot: (!bound.contains(&wall.id)).then_some(foot),
                lower: foot - foot_at(wall, at),
            };
            found.push(((way.abs() * 10.0).round() as i64, own));
        }
    }
    found.sort_by_key(|(way, own)| (*way, Reverse(own.wall)));
    let mut known = BTreeSet::new();
    found.retain(|(_, own)| known.insert([own.wall.min(own.host), own.wall.max(own.host)]));
    Ok(found.into_iter().map(|(_, own)| own).collect())
}

/// A layer under one straight piece of its head: its ground, and its foot and head as heights that rise evenly over the
/// ground, each given at the origin and by its rise along X and Y.
type Part = (Vec<DVec2>, DVec3, DVec3);

fn parts_of(wall: &Wall, layers: &[[DVec2; 4]]) -> Result<Vec<Part>> {
    let geo = WallGeo::new(wall)?;
    let (along, into) = (geo.d.truncate(), geo.b.truncate());
    let height = |at: f64, slope: f64, across: Option<f64>| {
        let rise = along * slope + into * across.unwrap_or_default();
        DVec3::new(wall.base + at - rise.dot(wall.start), rise.x, rise.y)
    };
    let mut out = Vec::new();
    for (index, ground) in layers.iter().enumerate() {
        let (bottom, drop) = wall.offsets(index);
        let foot = foot_of(wall, bottom);
        let foot = height(foot.at(0.0), foot.at(1.0) - foot.at(0.0), wall.cross.foot);
        let across = extent(&ground.map(|point| point - wall.start), along);
        let edge = edge_of(wall, index, drop, across);
        for piece in edge.iter().flat_map(|edge| edge.pieces()) {
            let ground = clip(ground, wall.start + along * piece.from.x, -along);
            let ground = clip(&ground, wall.start + along * piece.to.x, along);
            let head = height(piece.at(0.0), piece.slope(), wall.cross.top);
            out.push((ground, foot, head));
        }
    }
    Ok(out)
}

/// The ground that two parts share in plan, and that over which they have more than a touch of height in common.
fn shared((own, foot, head): &Part, (other, low, high): &Part) -> (Vec<DVec2>, Vec<DVec2>) {
    let turn = area(other).signum();
    let sides = other.iter().zip(other.iter().cycle().skip(1));
    let ground = sides.fold(own.clone(), |shape, (a, b)| {
        clip(&shape, *a, (*a - *b).perp() * turn)
    });
    let over = [head - low, high - foot, head - foot, high - low];
    let common = over.into_iter().fold(ground.clone(), |shape, over| {
        let rise = DVec2::new(over.y, over.z);
        if rise.length() > 1e-9 {
            clip(
                &shape,
                rise * ((LEAST - over.x) / rise.length_squared()),
                -rise,
            )
        } else if over.x > LEAST {
            shape
        } else {
            Vec::new()
        }
    });
    (ground, common)
}
