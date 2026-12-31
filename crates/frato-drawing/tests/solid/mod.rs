//! Small solids put together from flat faces, for the tests and the example. The application gets its
//! meshes from the geometry kernel.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
#![allow(dead_code)] // no program uses all of it

pub mod building;

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use frato_drawing::{Blank, Feature, PartRow};
use frato_geom::{DVec2, DVec3, Mesh};

/// How many flat strips stand for a round wall.
const STRIPS: usize = 32;

/// A flat face: the number of the face it belongs to and its loops, the outer one first.
type Face = (u32, Vec<Vec<DVec3>>);
/// A corner in millionths of a millimetre, so that equal corners are found.
type Key = [i64; 3];
type Side = (Key, Key);

/// Collects faces. The outer loop runs counter-clockwise seen from outside, holes the other way.
#[derive(Default)]
pub struct Solid {
    faces: Vec<Face>,
    next: u32,
}

impl Solid {
    pub fn face(&mut self, loops: Vec<Vec<DVec3>>) {
        self.faces.push((self.next, loops));
        self.next += 1;
    }

    /// Walls between two loops with the same number of corners; a round wall is one face. Seen from
    /// outside the solid, `near` runs clockwise.
    pub fn walls(&mut self, near: &[DVec3], far: &[DVec3], round: bool) {
        let count = near.len();
        for i in 0..count {
            let j = (i + 1) % count;
            self.faces
                .push((self.next, vec![vec![near[i], far[i], far[j], near[j]]]));
            if !round {
                self.next += 1;
            }
        }
        self.next += 1;
    }

    pub fn mesh(&self) -> Mesh {
        let mut mesh = Mesh::default();
        let mut sides: BTreeMap<Side, Vec<u32>> = BTreeMap::new();
        for (number, loops) in &self.faces {
            let normal = area(&loops[0]).normalize();
            for corners in loops {
                for (i, a) in corners.iter().enumerate() {
                    let b = corners[(i + 1) % corners.len()];
                    let (a, b) = (key(*a), key(b));
                    sides.entry((a.min(b), a.max(b))).or_default().push(*number);
                }
            }
            for triangle in triangles(loops, normal) {
                mesh.triangles.push(triangle.map(|corner| {
                    // As a kernel does it: corners come more than once and a hair off.
                    mesh.positions.push(corner - DVec3::X * 1e-13);
                    mesh.normals.push(normal);
                    mesh.positions.len() as u32 - 1
                }));
                mesh.triangle_faces.push(*number);
            }
        }
        // Sides between the same two faces form one edge of the solid.
        let mut edges: BTreeMap<(u32, u32), Vec<Side>> = BTreeMap::new();
        for ((a, b), numbers) in sides {
            assert_eq!(numbers.len(), 2, "open solid at {a:?} {b:?}");
            if numbers[0] != numbers[1] {
                let pair = (numbers[0].min(numbers[1]), numbers[0].max(numbers[1]));
                edges.entry(pair).or_default().push((a, b));
            }
        }
        for mut open in edges.into_values() {
            while let Some((start, mut end)) = open.pop() {
                let mut line = vec![start, end];
                while let Some(i) = open.iter().position(|s| s.0 == end || s.1 == end) {
                    let (a, b) = open.swap_remove(i);
                    end = if a == end { b } else { a };
                    line.push(end);
                }
                let point = |k: Key| DVec3::from(k.map(|v| v as f64 / 1e6));
                mesh.edges.push(line.into_iter().map(point).collect());
            }
        }
        mesh
    }
}

fn key(point: DVec3) -> Key {
    point.to_array().map(|v| (v * 1e6).round() as i64)
}

/// Twice the area of a loop, along its normal.
fn area(corners: &[DVec3]) -> DVec3 {
    (0..corners.len())
        .map(|i| corners[i].cross(corners[(i + 1) % corners.len()]))
        .sum()
}

/// Cuts ears off the outer loop after joining the holes to it.
fn triangles(loops: &[Vec<DVec3>], normal: DVec3) -> Vec<[DVec3; 3]> {
    let right = normal.any_orthonormal_vector();
    let up = normal.cross(right);
    let flat = |p: DVec3| DVec2::new(p.dot(right), p.dot(up));
    let mut ring = loops[0].clone();
    let mut holes: Vec<&Vec<DVec3>> = loops[1..].iter().collect();
    let far_right = |hole: &[DVec3]| {
        (0..hole.len())
            .max_by(|a, b| flat(hole[*a]).x.total_cmp(&flat(hole[*b]).x))
            .unwrap()
    };
    holes.sort_by(|a, b| flat(b[far_right(b)]).x.total_cmp(&flat(a[far_right(a)]).x));
    for hole in holes {
        let start = far_right(hole);
        let from = flat(hole[start]);
        let clear = |to: DVec2, ring: &[DVec3]| {
            (0..ring.len()).all(|i| {
                let (a, b) = (flat(ring[i]), flat(ring[(i + 1) % ring.len()]));
                let across = (to - from).perp_dot(a - from) * (to - from).perp_dot(b - from);
                let along = (b - a).perp_dot(from - a) * (b - a).perp_dot(to - a);
                across >= 0.0 || along >= 0.0
            })
        };
        let bridge = (0..ring.len())
            .filter(|i| flat(ring[*i]).x > from.x && clear(flat(ring[*i]), &ring))
            .min_by(|a, b| {
                let far = |i: &usize| flat(ring[*i]).distance(from);
                far(a).total_cmp(&far(b))
            })
            .unwrap();
        let mut joined = ring[..=bridge].to_vec();
        joined.extend((0..=hole.len()).map(|i| hole[(start + i) % hole.len()]));
        joined.extend_from_slice(&ring[bridge..]);
        ring = joined;
    }
    let mut out = Vec::new();
    while ring.len() > 2 {
        let count = ring.len();
        let ear = (0..count)
            .find(|i| {
                let (p, q, r) = (
                    ring[(i + count - 1) % count],
                    ring[*i],
                    ring[(i + 1) % count],
                );
                let (a, b, c) = (flat(p), flat(q), flat(r));
                (b - a).perp_dot(c - a) > 1e-9
                    && ring.iter().all(|x| {
                        let at = flat(*x);
                        [p, q, r].iter().any(|corner| corner.distance(*x) < 1e-9)
                            || (b - a).perp_dot(at - a) < -1e-9
                            || (c - b).perp_dot(at - b) < -1e-9
                            || (a - c).perp_dot(at - c) < -1e-9
                    })
            })
            .or_else(|| {
                // A corner on a straight line gives no triangle.
                (0..count).find(|i| {
                    let (a, b, c) = (
                        flat(ring[(i + count - 1) % count]),
                        flat(ring[*i]),
                        flat(ring[(i + 1) % count]),
                    );
                    (b - a).perp_dot(c - a).abs() <= 1e-9
                })
            })
            .expect("a simple face");
        let corners = [
            ring[(ear + count - 1) % count],
            ring[ear],
            ring[(ear + 1) % count],
        ];
        if (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .length()
            > 1e-9
        {
            out.push(corners);
        }
        ring.remove(ear);
    }
    out
}

/// A round loop about `centre`, counter-clockwise seen against `axis`.
pub fn circle(centre: DVec3, axis: DVec3, radius: f64) -> Vec<DVec3> {
    let right = axis.any_orthonormal_vector();
    let up = axis.cross(right);
    (0..STRIPS)
        .map(|i| {
            let angle = TAU * i as f64 / STRIPS as f64;
            centre + (right * angle.cos() + up * angle.sin()) * radius
        })
        .collect()
}

pub fn reversed(mut corners: Vec<DVec3>) -> Vec<DVec3> {
    corners.reverse();
    corners
}

/// What is cut into a profile before it grows into a solid.
pub struct Hole {
    /// In any direction.
    corners: Vec<DVec2>,
    /// The corners stand for a curve.
    round: bool,
}

impl Hole {
    pub fn new(corners: Vec<DVec2>) -> Self {
        Self {
            corners,
            round: false,
        }
    }

    pub fn round(centre: DVec2, diameter: f64) -> Self {
        let rim = circle(centre.extend(0.0), DVec3::Z, diameter / 2.0);
        Self {
            round: true,
            ..Self::new(rim.iter().map(|p| p.truncate()).collect())
        }
    }
}

/// A profile with holes that go through it. `lift` turns the profile into space; `along` is the way
/// it grows, square to it.
pub fn prism(
    outline: &[DVec2],
    holes: &[Hole],
    lift: impl Fn(DVec2) -> DVec3,
    along: DVec3,
) -> Mesh {
    let mut solid = Solid::default();
    let lifted = |corners: &[DVec2]| corners.iter().map(|p| lift(*p)).collect::<Vec<_>>();
    // Counter-clockwise seen against `along`, whatever the direction of the input.
    let turned = |corners: Vec<DVec3>| {
        if area(&corners).dot(along) > 0.0 {
            corners
        } else {
            reversed(corners)
        }
    };
    let outer = turned(lifted(outline));
    let holes: Vec<(Vec<DVec3>, bool)> = holes
        .iter()
        .map(|hole| (turned(lifted(&hole.corners)), hole.round))
        .collect();
    let far = |corners: &[DVec3]| corners.iter().map(|p| *p + along).collect::<Vec<_>>();
    let mut top = vec![far(&outer)];
    top.extend(holes.iter().map(|(hole, _)| reversed(far(hole))));
    let mut bottom = vec![reversed(outer.clone())];
    bottom.extend(holes.iter().map(|(hole, _)| hole.clone()));
    solid.face(top);
    solid.face(bottom);
    solid.walls(&reversed(outer.clone()), &reversed(far(&outer)), false);
    for (hole, round) in &holes {
        solid.walls(hole, &far(hole), *round);
    }
    solid.mesh()
}

pub fn rectangle(from: DVec2, to: DVec2) -> Vec<DVec2> {
    vec![from, DVec2::new(to.x, from.y), to, DVec2::new(from.x, to.y)]
}

/// A row with everything a sheet needs; the volume comes from the mesh, which is good enough here.
pub fn row(name: &str, number: &str, blank: Blank, mesh: Mesh, features: Vec<Feature>) -> PartRow {
    let net_volume = mesh.enclosed_volume();
    PartRow {
        name: name.into(),
        part_number: number.into(),
        count: 1,
        old: frato_drawing::OldParts::default(),
        material: "Fichte C24".into(),
        group: String::new(),
        comment: String::new(),
        problems: Vec::new(),
        net_volume,
        weight: Some(net_volume * 420e-9),
        blank,
        mesh,
        features,
        made_by: Vec::new(),
        edges: Vec::new(),
        begins: 0.0,
    }
}
