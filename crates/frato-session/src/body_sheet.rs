//! What a part sheet shows of a body that another program made: its round holes as holes, the places where its
//! flat faces meet, and no line for every flat strip of a round face. See `docs/specs/part-sheets.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_drawing::Feature;
use frato_geom::brep::Surface;
use frato_geom::{Brep, Cut, DVec3, Frame, Mesh, Shape, SharedBrep};
use frato_io_ifc::{Drill, round_holes, wood_along};
use frato_timber::{JointId, Part, PartCut};

use crate::geometry::{Evaluated, Geometry};

/// The places of a body with more flat faces than this get no dimensions: nobody could read them.
const MOST_FACES: usize = 40;
/// Flat faces that meet at less than this angle may be the strips of a round one, by its cosine: 30°.
const SMOOTH: f64 = 0.866;
/// So many of them in a row are round. A timber with a few flat bevels is none.
const LEAST_ROUND: usize = 8;

/// Two ends of an edge, the smaller one first, in ten-thousandths of a millimetre.
type Line = [[i64; 3]; 2];

pub(crate) struct Shown {
    /// What the dimensions come from, beside the cuts of the part, in its frame.
    pub cuts: Vec<Cut>,
    /// The body without its holes.
    whole: Shape,
    /// The body as the sheet draws it.
    pub mesh: Arc<Mesh>,
    /// What the sheet says if it cannot show everything, in English and in German.
    pub remark: Option<[String; 2]>,
}

/// `None` if the part is no body.
pub(crate) fn shown(part: &Part, done: &Evaluated, geometry: &dyn Geometry) -> Option<Shown> {
    let Shape::Body { frame, brep } = &part.blank else {
        return None;
    };
    let (whole, drills) = match round_holes(brep) {
        Some((whole, drills)) => (SharedBrep::new(whole).ok()?, drills),
        None => (brep.clone(), Vec::new()),
    };
    let reach = whole.bounds().map_or(0.0, |bounds| bounds.size().length());
    let holes = drills.iter().filter_map(|drill| hole(drill, frame, reach));
    let mut cuts: Vec<Cut> = holes.collect();
    let round = strips(&whole, frame);
    let is_plain = whole.faces.len() <= MOST_FACES && round.is_empty();
    let whole = Shape::Body {
        frame: *frame,
        brep: whole,
    };
    // With its holes drilled again their walls are round, and only the edges are drawn.
    let drilled = || {
        let joint = JointId(0);
        let again = cuts.iter().cloned().map(|cut| PartCut::new(joint, cut));
        let part = Part {
            blank: whole.clone(),
            cuts: again.chain(part.cuts.iter().cloned()).collect(),
            ..part.clone()
        };
        let made = geometry.evaluate(&part).ok()?;
        made.is_solid().then_some(made.mesh)
    };
    let drilled = (!cuts.is_empty()).then(drilled).flatten();
    let mesh = drilled.unwrap_or_else(|| Arc::clone(&done.mesh));
    let mesh = if round.is_empty() {
        mesh
    } else {
        Arc::new(smoothed(&mesh, &round))
    };
    // Its faces say where something begins and ends.
    if is_plain {
        cuts.push(Cut::Remove(whole.clone()));
    }
    let remark = (!is_plain).then(|| {
        [
            "Not every hole and notch has its size here. Measure the rest on the model.",
            "Nicht alle Bohrungen und Ausschnitte sind bemaßt. Rest im Modell messen.",
        ]
        .map(str::to_owned)
    });
    Some(Shown {
        cuts,
        whole,
        mesh,
        remark,
    })
}

impl Shown {
    /// A hole is measured where it goes into the wood, not where it goes into the box around the body. `start` is
    /// how far the sheet moves the part along its length.
    pub fn in_the_wood(&self, feature: Feature, start: f64) -> Feature {
        let Feature::Bore {
            point,
            direction,
            diameter,
            depth,
        } = feature
        else {
            return feature;
        };
        let ends = || {
            let Shape::Body { frame, brep } = &self.whole else {
                return None;
            };
            let from = frame.point_to_local(point - DVec3::X * start);
            let crossed = wood_along(brep, from, frame.vector_to_local(direction))?;
            let first = *crossed.iter().find(|at| **at >= -1e-3)?;
            let last = depth.or(crossed.last().copied())?;
            (first < last).then_some([first, last])
        };
        match ends() {
            Some([from, to]) => Feature::Hole {
                from: point + direction * from,
                to: point + direction * to,
                diameter,
                is_through: depth.is_none(),
            },
            None => feature,
        }
    }
}

/// The cylinder of a hole in a body in `frame` that is `reach` long at most.
fn hole(drill: &Drill, frame: &Frame, reach: f64) -> Option<Cut> {
    let along = drill.direction;
    // One that goes through begins before the body and ends behind it.
    let (from, height) = match drill.depth {
        Some(depth) => (drill.origin, depth),
        None => (drill.origin - along * reach, 3.0 * reach),
    };
    let across = along.any_orthonormal_vector();
    let axes = Frame::new(from, across, along.cross(across)).ok()?;
    let axes = frame.compose(&axes).ok()?;
    let shape = Shape::cylinder(axes, drill.diameter / 2.0, height).ok()?;
    Some(Cut::Remove(shape))
}

fn key(point: DVec3) -> [i64; 3] {
    point.to_array().map(|value| (value * 1e4).round() as i64)
}

fn line(a: DVec3, b: DVec3) -> Line {
    let (a, b) = (key(a), key(b));
    if a <= b { [a, b] } else { [b, a] }
}

/// The edges between the flat strips of round faces.
fn strips(brep: &Brep, frame: &Frame) -> BTreeSet<Line> {
    let normal = |face: u32| {
        let face = brep.faces.get(usize::try_from(face).ok()?)?;
        match &face.surface {
            Surface::Plane(plane) if face.forward => Some(plane.z()),
            Surface::Plane(plane) => Some(-plane.z()),
            _ => None,
        }
    };
    let all: Vec<u32> = (0u32..).take(brep.faces.len()).collect();
    let mut groups = Groups::default();
    let mut smooth = Vec::new();
    for (edge, faces) in brep.uses(&all) {
        let [a, b] = *faces.as_slice() else { continue };
        let (Some(first), Some(second)) = (normal(a), normal(b)) else {
            continue;
        };
        if first.dot(second) > SMOOTH {
            groups.join(a, b);
            smooth.push((edge, a));
        }
    }
    let mut sizes: BTreeMap<u32, usize> = BTreeMap::new();
    for face in all {
        *sizes.entry(groups.first(face)).or_default() += 1;
    }
    let is_round = |face: u32| {
        sizes
            .get(&groups.first(face))
            .is_some_and(|n| *n >= LEAST_ROUND)
    };
    let point = |vertex: u32| brep.vertices.get(usize::try_from(vertex).ok()?);
    let ends = |edge: u32| {
        let [a, b] = brep.edges.get(usize::try_from(edge).ok()?)?.vertices;
        let seen = |vertex: u32| point(vertex).map(|at| frame.point_to_world(*at));
        Some(line(seen(a)?, seen(b)?))
    };
    let smooth = smooth.into_iter().filter(|(_, face)| is_round(*face));
    smooth.filter_map(|(edge, _)| ends(edge)).collect()
}

/// The mesh without these edges. The faces beside each count as one, so that its outline is drawn where it
/// turns away.
fn smoothed(mesh: &Mesh, gone: &BTreeSet<Line>) -> Mesh {
    let point = |index: &u32| mesh.positions.get(usize::try_from(*index).ok()?).copied();
    let mut beside: BTreeMap<Line, u32> = BTreeMap::new();
    let mut groups = Groups::default();
    for ([a, b, c], face) in mesh.triangles.iter().zip(&mesh.triangle_faces) {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let (Some(from), Some(to)) = (point(from), point(to)) else {
                continue;
            };
            let side = line(from, to);
            if gone.contains(&side) {
                let other = *beside.entry(side).or_insert(*face);
                groups.join(other, *face);
            }
        }
    }
    let is_kept = |edge: &&Vec<DVec3>| match edge.as_slice() {
        [a, b] => !gone.contains(&line(*a, *b)),
        _ => true,
    };
    Mesh {
        triangle_faces: mesh
            .triangle_faces
            .iter()
            .map(|face| groups.first(*face))
            .collect(),
        edges: mesh.edges.iter().filter(is_kept).cloned().collect(),
        ..mesh.clone()
    }
}

/// Faces that belong together, known by the first one of each group.
#[derive(Default)]
struct Groups(BTreeMap<u32, u32>);

impl Groups {
    fn first(&self, mut face: u32) -> u32 {
        while let Some(next) = self.0.get(&face) {
            face = *next;
        }
        face
    }

    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.first(a), self.first(b));
        if a != b {
            self.0.insert(a.max(b), a.min(b));
        }
    }
}
