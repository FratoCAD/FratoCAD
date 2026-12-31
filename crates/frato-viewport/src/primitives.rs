//! Small mesh builders for tests, demos and tools.

use frato_geom::{DVec3, Mesh};

/// A box with flat-shaded faces and its twelve edges. Face indices 0..6 are -X, +X, -Y, +Y, -Z, +Z.
pub fn box_mesh(min: DVec3, max: DVec3) -> Mesh {
    let mut mesh = Mesh::default();
    let corner = |x: bool, y: bool, z: bool| {
        DVec3::new(
            if x { max.x } else { min.x },
            if y { max.y } else { min.y },
            if z { max.z } else { min.z },
        )
    };
    // Each face: normal and four corners counter-clockwise seen from outside.
    let faces: [(DVec3, [DVec3; 4]); 6] = [
        (
            -DVec3::X,
            [
                corner(false, true, false),
                corner(false, false, false),
                corner(false, false, true),
                corner(false, true, true),
            ],
        ),
        (
            DVec3::X,
            [
                corner(true, false, false),
                corner(true, true, false),
                corner(true, true, true),
                corner(true, false, true),
            ],
        ),
        (
            -DVec3::Y,
            [
                corner(false, false, false),
                corner(true, false, false),
                corner(true, false, true),
                corner(false, false, true),
            ],
        ),
        (
            DVec3::Y,
            [
                corner(true, true, false),
                corner(false, true, false),
                corner(false, true, true),
                corner(true, true, true),
            ],
        ),
        (
            -DVec3::Z,
            [
                corner(false, true, false),
                corner(true, true, false),
                corner(true, false, false),
                corner(false, false, false),
            ],
        ),
        (
            DVec3::Z,
            [
                corner(false, false, true),
                corner(true, false, true),
                corner(true, true, true),
                corner(false, true, true),
            ],
        ),
    ];
    for (face, (normal, corners)) in (0u32..).zip(faces) {
        let base = u32::try_from(mesh.positions.len()).unwrap_or(0);
        for c in corners {
            mesh.positions.push(c);
            mesh.normals.push(normal);
        }
        mesh.triangles.push([base, base + 1, base + 2]);
        mesh.triangles.push([base, base + 2, base + 3]);
        mesh.triangle_faces.push(face);
        mesh.triangle_faces.push(face);
    }
    let pairs = [
        // bottom ring, top ring, verticals
        ((false, false, false), (true, false, false)),
        ((true, false, false), (true, true, false)),
        ((true, true, false), (false, true, false)),
        ((false, true, false), (false, false, false)),
        ((false, false, true), (true, false, true)),
        ((true, false, true), (true, true, true)),
        ((true, true, true), (false, true, true)),
        ((false, true, true), (false, false, true)),
        ((false, false, false), (false, false, true)),
        ((true, false, false), (true, false, true)),
        ((true, true, false), (true, true, true)),
        ((false, true, false), (false, true, true)),
    ];
    for ((ax, ay, az), (bx, by, bz)) in pairs {
        mesh.edges
            .push(vec![corner(ax, ay, az), corner(bx, by, bz)]);
    }
    mesh
}

/// A cylinder along Z from the origin, with a smooth wall (face 0), bottom (1) and top (2). The
/// edges are its two rims.
pub fn cylinder_mesh(radius: f64, length: f64, sides: u32) -> Mesh {
    let sides = sides.clamp(3, 720);
    let rim: Vec<DVec3> = (0..sides)
        .map(|i| {
            let angle = std::f64::consts::TAU * f64::from(i) / f64::from(sides);
            DVec3::new(angle.cos(), angle.sin(), 0.0)
        })
        .collect();
    let up = DVec3::Z * length;
    let mut mesh = Mesh::default();
    // Four rings: the wall below and above, the bottom, the top.
    for (height, normal) in [
        (DVec3::ZERO, None),
        (up, None),
        (DVec3::ZERO, Some(-DVec3::Z)),
        (up, Some(DVec3::Z)),
    ] {
        for direction in &rim {
            mesh.positions.push(*direction * radius + height);
            mesh.normals.push(normal.unwrap_or(*direction));
        }
    }
    for i in 0..sides {
        let next = (i + 1) % sides;
        for triangle in [[i, next, sides + next], [i, sides + next, sides + i]] {
            mesh.triangles.push(triangle);
            mesh.triangle_faces.push(0);
        }
    }
    for i in 1..sides - 1 {
        let (bottom, top) = (2 * sides, 3 * sides);
        mesh.triangles.push([bottom, bottom + i + 1, bottom + i]);
        mesh.triangle_faces.push(1);
        mesh.triangles.push([top, top + i, top + i + 1]);
        mesh.triangle_faces.push(2);
    }
    for height in [DVec3::ZERO, up] {
        let around = rim.iter().chain(rim.first());
        let line = around.map(|direction| *direction * radius + height);
        mesh.edges.push(line.collect());
    }
    mesh
}
