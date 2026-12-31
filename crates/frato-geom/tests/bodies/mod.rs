//! Bodies made by hand. The tests of other crates use them too.

use std::f64::consts::TAU;

use frato_geom::brep::{Curve, Edge, EdgeUse, Face, Loop, Piece, Surface};
use frato_geom::{Brep, DVec3, Frame};

/// A straight body from height 0 to `height` over a polygon, whose corners go round against the
/// clock seen from above, with round holes given by centre and radius.
pub fn prism(corners: &[[f64; 2]], holes: &[([f64; 2], f64)], height: f64) -> Brep {
    let mut brep = Brep {
        tolerance: 1e-3,
        ..Brep::default()
    };
    let count = corners.len() as u32;
    for z in [0.0, height] {
        let points = corners.iter().map(|[x, y]| DVec3::new(*x, *y, z));
        brep.vertices.extend(points);
    }
    // First the edges below, then those above, then the upright ones, each at its corner.
    let after = |corner: u32| (corner + 1) % count;
    let below = (0..count).map(|c| [c, after(c)]);
    let above = (0..count).map(|c| [count + c, count + after(c)]);
    let upright = (0..count).map(|c| [c, count + c]);
    for [from, to] in below.chain(above).chain(upright) {
        let (a, b) = (brep.vertices[from as usize], brep.vertices[to as usize]);
        brep.edges.push(Edge {
            curve: Curve::Line {
                origin: a,
                direction: (b - a).normalize(),
            },
            range: [0.0, a.distance(b)],
            vertices: [from, to],
        });
    }
    let used = |edge, forward| EdgeUse { edge, forward };
    let level = |z: f64| Surface::Plane(Frame::WORLD.moved(DVec3::Z * z).unwrap());
    let mut lids = [
        vec![Loop::Edges(
            (0..count).rev().map(|c| used(c, false)).collect(),
        )],
        vec![Loop::Edges(
            (0..count).map(|c| used(count + c, true)).collect(),
        )],
    ];
    for corner in 0..count {
        let (a, b) = (
            brep.vertices[corner as usize],
            brep.vertices[after(corner) as usize],
        );
        // X along the side and Y up make Z look out of the body.
        let surface = Surface::Plane(Frame::new(a, b - a, DVec3::Z).unwrap());
        let ring = vec![
            used(corner, true),
            used(2 * count + after(corner), true),
            used(count + corner, false),
            used(2 * count + corner, false),
        ];
        brep.faces.push(Face {
            surface,
            forward: true,
            loops: vec![Loop::Edges(ring)],
        });
    }
    for ([x, y], radius) in holes {
        let first = brep.edges.len() as u32;
        let frame = Frame::WORLD.moved(DVec3::new(*x, *y, 0.0)).unwrap();
        for z in [0.0, height] {
            let frame = frame.moved(DVec3::Z * z).unwrap();
            let point = brep.vertices.len() as u32;
            brep.vertices.push(frame.origin() + DVec3::X * *radius);
            brep.edges.push(Edge {
                curve: Curve::Circle {
                    frame,
                    radius: *radius,
                },
                range: [0.0, TAU],
                vertices: [point; 2],
            });
        }
        // Holes go round the other way than the outline of their face.
        lids[0].push(Loop::Edges(vec![used(first, true)]));
        lids[1].push(Loop::Edges(vec![used(first + 1, false)]));
        brep.faces.push(Face {
            surface: Surface::Cylinder {
                frame,
                radius: *radius,
            },
            forward: false,
            loops: vec![
                Loop::Edges(vec![used(first, false)]),
                Loop::Edges(vec![used(first + 1, true)]),
            ],
        });
    }
    for (loops, (z, forward)) in lids.into_iter().zip([(0.0, false), (height, true)]) {
        brep.faces.push(Face {
            surface: level(z),
            forward,
            loops,
        });
    }
    brep.pieces.push(Piece {
        shells: vec![(0..brep.faces.len() as u32).collect()],
    });
    brep
}

/// From the origin to (`x`, `y`, `z`).
pub fn cuboid([x, y, z]: [f64; 3]) -> Brep {
    prism(&[[0.0, 0.0], [x, 0.0], [x, y], [0.0, y]], &[], z)
}

/// A box without its last face, the one on top.
pub fn open_box(size: [f64; 3]) -> Brep {
    let mut brep = cuboid(size);
    brep.faces.pop();
    brep.pieces[0].shells[0].pop();
    brep
}
