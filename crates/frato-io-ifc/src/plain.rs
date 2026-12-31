//! Finds the round holes and pegs of a body whose other faces are flat, so that a timber with drillings
//! can be read as one.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

use frato_geom::brep::{Curve, Face, Loop, Surface};
use frato_geom::{Brep, DVec3, Frame};

use crate::shape::{Faces, GAP};

/// Directions that differ by less than this, as the sine of the angle, are the same.
const SAME_WAY: f64 = 1e-6;

/// The wall of a round hole or of a round peg between two flat faces that are square to it.
pub(crate) struct Run {
    pub from: DVec3,
    pub to: DVec3,
    pub radius: f64,
    pub is_peg: bool,
}

/// Where a wall ends.
struct End {
    /// Along the axis.
    height: f64,
    /// The angle of all edges there.
    turn: f64,
    edges: BTreeSet<u32>,
    /// The flat face behind them.
    face: usize,
}

fn item<T>(all: &[T], index: u32) -> Option<&T> {
    all.get(usize::try_from(index).ok()?)
}

/// Whether two directions are the same or opposite.
fn is_along(a: DVec3, b: DVec3) -> bool {
    a.cross(b).length() < SAME_WAY
}

/// The flat faces of a body without the outlines of its round holes and pegs, and these. `None` if it has
/// any other round faces.
pub(crate) fn plain(brep: &Brep) -> Option<(Faces, Vec<Run>)> {
    let all: Vec<u32> = (0..u32::try_from(brep.faces.len()).ok()?).collect();
    let uses = brep.uses(&all);
    // In which of its outlines a face uses an edge.
    let mut places: BTreeMap<(usize, u32), usize> = BTreeMap::new();
    for (index, face) in brep.faces.iter().enumerate() {
        for (place, ring) in face.loops.iter().enumerate() {
            if let Loop::Edges(ring) = ring {
                places.extend(ring.iter().map(|used| ((index, used.edge), place)));
            }
        }
    }
    // The outlines in flat faces that belong to a hole, by face and place.
    let mut rims: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut walls: BTreeSet<u32> = BTreeSet::new();
    let mut runs = Vec::new();
    for first in &all {
        let face = item(&brep.faces, *first)?;
        let (axis, radius) = match &face.surface {
            Surface::Plane(_) => continue,
            Surface::Cylinder { frame, radius } => (frame, *radius),
            _ => return None,
        };
        if !walls.insert(*first) {
            continue;
        }
        let ends = ends_of(brep, &uses, *first, (axis, radius), &mut walls)?;
        let [from, to] = ends.as_slice() else {
            return None;
        };
        let at = |end: &End| axis.point_to_world(DVec3::Z * end.height);
        runs.push(Run {
            from: at(from),
            to: at(to),
            radius,
            is_peg: face.forward,
        });
        for end in &ends {
            let place = *places.get(&(end.face, *end.edges.first()?))?;
            let Loop::Edges(ring) = brep.faces.get(end.face)?.loops.get(place)? else {
                return None;
            };
            let is_whole = (end.turn - TAU).abs() <= SAME_WAY
                && ring.len() == end.edges.len()
                && ring.iter().all(|used| end.edges.contains(&used.edge));
            if !is_whole {
                return None;
            }
            rims.insert((end.face, place));
        }
    }
    let mut faces = Faces {
        points: brep.vertices.clone(),
        rings: Vec::new(),
    };
    for (index, face) in brep.faces.iter().enumerate() {
        if !matches!(face.surface, Surface::Plane(_)) {
            continue;
        }
        let rings = face.loops.iter().enumerate();
        let rings = rings.filter(|(ring, _)| !rims.contains(&(index, *ring)));
        let rings = rings.map(|(_, ring)| corners(brep, ring));
        let rings = rings.collect::<Option<Vec<_>>>()?;
        if !rings.is_empty() {
            faces.rings.push(rings);
        }
    }
    Some((faces, runs))
}

/// The corners of an outline of straight edges.
fn corners(brep: &Brep, ring: &Loop) -> Option<Vec<u32>> {
    let Loop::Edges(uses) = ring else {
        return None;
    };
    let corners = uses.iter().map(|used| {
        let edge = item(&brep.edges, used.edge)?;
        let [a, b] = edge.vertices;
        let is_straight = matches!(edge.curve, Curve::Line { .. });
        is_straight.then_some(if used.forward { a } else { b })
    });
    corners.collect()
}

/// Goes round a wall from face to face and gives back where it ends. The faces are added to `walls`.
fn ends_of(
    brep: &Brep,
    uses: &BTreeMap<u32, Vec<u32>>,
    first: u32,
    (axis, radius): (&Frame, f64),
    walls: &mut BTreeSet<u32>,
) -> Option<Vec<End>> {
    let is_on = |point: DVec3| axis.point_to_local(point).truncate().length() <= GAP;
    let goes_on = |face: &Face| match &face.surface {
        Surface::Cylinder { frame, radius: r } => {
            (r - radius).abs() <= GAP && is_along(frame.z(), axis.z()) && is_on(frame.origin())
        }
        _ => false,
    };
    let forward = item(&brep.faces, first)?.forward;
    let (mut next, mut ends) = (vec![first], Vec::<End>::new());
    while let Some(index) = next.pop() {
        let wall = item(&brep.faces, index)?;
        if wall.forward != forward {
            return None;
        }
        for ring in &wall.loops {
            let Loop::Edges(ring) = ring else {
                return None;
            };
            for used in ring {
                let (mut behind, mut is_seam) = (None, true);
                for other in uses.get(&used.edge)? {
                    let face = item(&brep.faces, *other)?;
                    if goes_on(face) {
                        if walls.insert(*other) {
                            next.push(*other);
                        }
                    } else if matches!(face.surface, Surface::Plane(_)) && is_seam {
                        behind = usize::try_from(*other).ok();
                        is_seam = false;
                    } else {
                        return None;
                    }
                }
                if is_seam {
                    continue;
                }
                let (face, edge) = (behind?, item(&brep.edges, used.edge)?);
                let Curve::Circle { frame, .. } = &edge.curve else {
                    return None;
                };
                if !is_on(frame.origin()) || !is_along(frame.z(), axis.z()) {
                    return None;
                }
                let height = axis.point_to_local(frame.origin()).z;
                let turn = edge.range[1] - edge.range[0];
                let mut known = ends.iter_mut();
                match known.find(|end| (end.height - height).abs() <= GAP) {
                    Some(end) if end.face == face => {
                        if end.edges.insert(used.edge) {
                            end.turn += turn;
                        }
                    }
                    Some(_) => return None,
                    None => ends.push(End {
                        height,
                        turn,
                        edges: BTreeSet::from([used.edge]),
                        face,
                    }),
                }
            }
        }
    }
    Some(ends)
}
