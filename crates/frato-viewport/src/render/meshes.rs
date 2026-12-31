//! Meshes made ready for the graphics card.

use std::collections::HashMap;
use std::sync::Arc;

use frato_geom::{DVec3, Mesh};

use super::buffers::{EdgeInstance, MeshVertex};

/// A mesh as the graphics card takes it.
pub(super) struct Shape {
    pub vertices: Vec<MeshVertex>,
    pub indices: Vec<u32>,
    pub edges: Vec<EdgeInstance>,
    /// Positions are stored relative to this point (mesh-local), for f32 precision.
    pub centre: DVec3,
}

pub(super) fn mesh_key(mesh: &Arc<Mesh>) -> usize {
    Arc::as_ptr(mesh) as usize
}

impl Shape {
    pub fn new(mesh: &Mesh) -> Self {
        let centre = mesh.bounds().map_or(DVec3::ZERO, |b| b.centre());
        let count = mesh.positions.len();
        let valid = |i: u32| usize::try_from(i).is_ok_and(|i| i < count);
        let triangles: Vec<[u32; 3]> = mesh
            .triangles
            .iter()
            .copied()
            .filter(|t| t.iter().all(|&i| valid(i)))
            .collect();
        // Normals: use the supplied ones, or average the face normals.
        let normals: Vec<DVec3> = if mesh.normals.len() == count {
            mesh.normals.clone()
        } else {
            let at = |i: u32| position(mesh, i).unwrap_or_default();
            let mut acc = vec![DVec3::ZERO; count];
            for [a, b, c] in &triangles {
                let n = (at(*b) - at(*a)).cross(at(*c) - at(*a));
                for i in [a, b, c] {
                    if let Some(slot) = usize::try_from(*i).ok().and_then(|i| acc.get_mut(i)) {
                        *slot += n;
                    }
                }
            }
            acc.into_iter().map(|n| n.normalize_or_zero()).collect()
        };
        let vertices: Vec<MeshVertex> = mesh
            .positions
            .iter()
            .zip(&normals)
            .map(|(p, n)| MeshVertex {
                pos: (*p - centre).as_vec3().to_array(),
                normal: n.as_vec3().to_array(),
            })
            .collect();
        let mut indices = triangles.into_flattened();
        if vertices.is_empty() {
            indices.clear();
        }
        Self {
            vertices,
            indices,
            edges: edges(mesh, centre),
            centre,
        }
    }
}

fn position(mesh: &Mesh, index: u32) -> Option<DVec3> {
    mesh.positions.get(usize::try_from(index).ok()?).copied()
}

type Key = [u64; 3];

fn key(point: DVec3) -> Key {
    // Adding zero makes one number of the two zeros.
    (point + 0.0).to_array().map(f64::to_bits)
}

/// A side of a triangle.
#[derive(Clone, Copy)]
struct Side {
    face: u32,
    normal: DVec3,
}

/// The triangles of a mesh by their sides. Neighbours share the very same points, and each of them
/// has the way from one to the other on its left.
struct Neighbours {
    /// The way along each side, in the order of the triangles.
    ways: Vec<(DVec3, DVec3, Side)>,
    by_way: HashMap<(Key, Key), Side>,
    /// Points of each face, enough to know how far it reaches.
    points: HashMap<u32, Vec<DVec3>>,
}

impl Neighbours {
    fn new(mesh: &Mesh) -> Self {
        let mut ways = Vec::with_capacity(mesh.triangles.len() * 3);
        let mut points: HashMap<u32, Vec<DVec3>> = HashMap::new();
        for (triangle, face) in mesh.triangles.iter().zip(&mesh.triangle_faces) {
            let [Some(a), Some(b), Some(c)] = triangle.map(|index| position(mesh, index)) else {
                continue;
            };
            let Some(normal) = (b - a).cross(c - a).try_normalize() else {
                continue;
            };
            let side = Side {
                face: *face,
                normal,
            };
            ways.extend([(a, b, side), (b, c, side), (c, a, side)]);
            points.entry(*face).or_default().extend([a, b, c]);
        }
        for list in points.values_mut() {
            // A face with very many corners is known well enough by some of them.
            const ENOUGH: usize = 64;
            let step = list.len().div_ceil(ENOUGH).max(1);
            *list = list.iter().copied().step_by(step).collect();
        }
        let by_way = ways.iter().map(|(a, b, side)| ((key(*a), key(*b)), *side));
        Self {
            by_way: by_way.collect(),
            ways,
            points,
        }
    }

    /// The triangle to the left of the way from one point to another.
    fn left_of(&self, a: DVec3, b: DVec3) -> Option<Side> {
        self.by_way.get(&(key(a), key(b))).copied()
    }

    /// The normal beside an edge and how far the face reaches from it.
    fn beside(&self, side: Side, a: DVec3, b: DVec3) -> (DVec3, f64) {
        let inwards = side.normal.cross(b - a).normalize_or_zero();
        let points = self.points.get(&side.face).into_iter().flatten();
        let reach = points.fold(0.0, |most: f64, point| most.max((*point - a).dot(inwards)));
        (side.normal, reach)
    }
}

/// The edges, and the lines inside round faces, of which the shader draws those that separate a side
/// that is seen from one that is not. The edges of a solid do not contain them, and a round post
/// would have no sides without them.
fn edges(mesh: &Mesh, centre: DVec3) -> Vec<EdgeInstance> {
    /// Cosine of the angle up to which two triangles are in one plane.
    const FLAT: f64 = 0.999_99;
    /// The same for two that are neighbours in a round face.
    const SMOOTH: f64 = 0.9;
    let neighbours = Neighbours::new(mesh);
    let mut lines = Vec::new();
    let mut push = |(a, start): (DVec3, f64), (b, end): (DVec3, f64), sides: Option<[Side; 2]>| {
        let [one, other] = sides.map_or([(DVec3::ZERO, 0.0); 2], |[one, other]| {
            [neighbours.beside(one, a, b), neighbours.beside(other, b, a)]
        });
        let ends = ((a - centre, start), (b - centre, end));
        lines.push(EdgeInstance::new(ends.0, ends.1, one, other));
    };
    for line in &mesh.edges {
        let mut run = 0.0;
        for (a, b) in line.iter().zip(line.iter().skip(1)) {
            let end = run + a.distance(*b);
            let sides = neighbours.left_of(*a, *b).zip(neighbours.left_of(*b, *a));
            let sides = sides.map(|(one, other)| [one, other]);
            // Where the kernel has divided a flat face, or closed a round one, there is nothing to see.
            let nothing = sides.is_some_and(|[one, other]| {
                let turn = one.normal.dot(other.normal);
                turn > FLAT || (one.face == other.face && turn > SMOOTH)
            });
            let start = if nothing {
                EdgeInstance::INSIDE
            } else if line.len() == 2 {
                EdgeInstance::STRAIGHT
            } else {
                run
            };
            push((*a, start), (*b, end), sides);
            run = end;
        }
    }
    for (a, b, one) in &neighbours.ways {
        let Some(other) = neighbours.left_of(*b, *a) else {
            continue;
        };
        let once = key(*a) < key(*b);
        if once && one.face == other.face && one.normal.dot(other.normal) < FLAT {
            push((*a, EdgeInstance::INSIDE), (*b, 0.0), Some([*one, other]));
        }
    }
    lines
}
