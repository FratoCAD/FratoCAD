//! The files are read back, GLB with a reader of somebody else, and measured against sizes worked out by hand.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use frato_geom::{DVec3, Frame, Mesh};
use frato_io_mesh::{Item, MeshError, Surface, glb, stl};
use gltf::Gltf;

/// A box from the origin of its frame on, with corners of its own for each side.
fn cuboid(size: [f64; 3]) -> Mesh {
    let mut mesh = Mesh::default();
    for axis in 0..3 {
        for is_far in [false, true] {
            let first = u32::try_from(mesh.positions.len()).unwrap();
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for (a, b) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                let mut corner = [0.0; 3];
                corner[axis] = if is_far { size[axis] } else { 0.0 };
                (corner[u], corner[v]) = (a * size[u], b * size[v]);
                mesh.positions.push(DVec3::from(corner));
                let mut normal = [0.0; 3];
                normal[axis] = if is_far { 1.0 } else { -1.0 };
                mesh.normals.push(DVec3::from(normal));
            }
            for [a, b, c] in [[0, 1, 2], [0, 2, 3]] {
                let [b, c] = if is_far { [b, c] } else { [c, b] };
                mesh.triangles.push([first + a, first + b, first + c]);
            }
        }
    }
    mesh
}

fn item<'a>(name: &'a str, mesh: &'a Mesh, frame: &'a Frame) -> Item<'a> {
    Item {
        name,
        number: "",
        material: "C24",
        mesh,
        frame,
        colour: [255, 188, 0],
        surface: Surface::Dull,
    }
}

/// The corners of every node in the world of the file, by its name.
fn corners(file: &Gltf) -> Vec<(String, Vec<[f32; 3]>)> {
    let data = file.blob.as_deref().unwrap();
    let scene = file.default_scene().unwrap();
    let top = scene.nodes().next().unwrap();
    let times = |m: [[f32; 4]; 4], p: [f32; 4]| -> [f32; 4] {
        std::array::from_fn(|row| (0..4).map(|k| m[k][row] * p[k]).sum())
    };
    let nodes = top.children().map(|node| {
        let own = node.mesh().unwrap().primitives().next().unwrap();
        let read = own.reader(|_| Some(data)).read_positions().unwrap();
        let read = read.map(|[x, y, z]| {
            let placed = times(node.transform().matrix(), [x, y, z, 1.0]);
            let [x, y, z, _] = times(top.transform().matrix(), placed);
            [x, y, z]
        });
        (node.name().unwrap().to_owned(), read.collect())
    });
    nodes.collect()
}

fn bounds(points: &[[f32; 3]]) -> [[f32; 3]; 2] {
    let edge = |of: fn(f32, f32) -> f32| {
        let all = points.iter().copied();
        all.reduce(|a, b| std::array::from_fn(|k| of(a[k], b[k])))
    };
    [edge(f32::min).unwrap(), edge(f32::max).unwrap()]
}

#[test]
fn a_viewer_finds_each_part_in_metres_with_y_up() {
    let mesh = cuboid([2000.0, 100.0, 200.0]);
    let along = Frame::new(DVec3::new(1000.0, 500.0, 3000.0), DVec3::X, DVec3::Y).unwrap();
    // It runs along Y, and its width goes back along X.
    let across = Frame::new(DVec3::ZERO, DVec3::Y, DVec3::NEG_X).unwrap();
    let items = [
        Item {
            number: "7",
            ..item("Pfette", &mesh, &along)
        },
        item("Schwelle", &mesh, &across),
        Item {
            colour: [0, 0, 255],
            surface: Surface::Glass,
            ..item("Scheibe", &mesh, &across)
        },
    ];
    let written = glb("Haus", &items, 1.0).unwrap();
    assert_eq!(written.moved_from, None);
    let file = Gltf::from_slice(&written.bytes).unwrap();
    // The three have one shape, and two of them one look.
    assert_eq!(file.accessors().count(), 3);
    assert_eq!((file.meshes().count(), file.materials().count()), (2, 2));
    let found = corners(&file);
    let found: Vec<_> = found
        .iter()
        .map(|(name, points)| (name.as_str(), bounds(points)))
        .collect();
    // Up is Y, and what was Y before goes along -Z.
    let sill = [[-0.1, 0.0, -2.0], [0.0, 0.2, 0.0]];
    let by_hand = [
        ("Pfette", [[1.0, 3.0, -0.6], [3.0, 3.2, -0.5]]),
        ("Schwelle", sill),
        ("Scheibe", sill),
    ];
    for ((name, box_), (own, expected)) in found.iter().zip(&by_hand) {
        assert_eq!(name, own);
        for (a, b) in box_.iter().flatten().zip(expected.iter().flatten()) {
            assert!((a - b).abs() < 1e-5, "{name}: {box_:?}");
        }
    }
    assert_eq!(found.len(), 3);
    let look = file.materials().next().unwrap();
    let [r, g, b, a] = look.pbr_metallic_roughness().base_color_factor();
    // 188 of 255 on the screen is half the light.
    assert!((r - 1.0).abs() < 1e-6 && (g - 0.503).abs() < 1e-3 && b == 0.0 && a == 1.0);
    let glass = file.materials().nth(1).unwrap();
    assert_eq!(glass.alpha_mode(), gltf::material::AlphaMode::Blend);
    let text = String::from_utf8_lossy(&written.bytes);
    assert!(text.contains(r#""extras":{"material":"C24","number":"7"}"#));
}

/// The normal and the corners of each triangle.
fn read_stl(bytes: &[u8]) -> Vec<[DVec3; 4]> {
    let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap());
    assert_eq!(bytes.len(), 84 + 50 * usize::try_from(count).unwrap());
    let number = |at: &[u8]| f64::from(f32::from_le_bytes(at.try_into().unwrap()));
    let vector = |at: &[u8]| DVec3::new(number(&at[0..4]), number(&at[4..8]), number(&at[8..12]));
    let one = |own: &[u8]| std::array::from_fn(|k| vector(&own[12 * k..12 * k + 12]));
    bytes[84..].chunks(50).map(one).collect()
}

#[test]
fn a_printer_gets_closed_bodies_to_scale_near_the_origin() {
    let mesh = cuboid([2000.0, 100.0, 200.0]);
    let near = DVec3::new(1000.0, 500.0, 3000.0);
    // A site 500 km away: its ground in whole metres becomes the origin.
    let site = DVec3::new(5e8, 2e8, 0.0);
    let ground = DVec3::new(500_002_000.0, 200_001_000.0, 3000.0);
    // Where, the scale, the origin that is taken instead, the lowest corner in the file.
    let cases = [
        (near, 1.0, None, near),
        (near, 0.02, None, near * 0.02),
        (
            site + near,
            1.0,
            Some(ground),
            DVec3::new(-1000.0, -500.0, 0.0),
        ),
    ];
    for (place, scale, moved_from, low) in cases {
        let frame = Frame::new(place, DVec3::X, DVec3::Y).unwrap();
        let written = stl(&[item("Pfette", &mesh, &frame)], scale).unwrap();
        assert_eq!(written.moved_from, moved_from);
        assert!(!written.bytes.starts_with(b"solid"));
        let read = read_stl(&written.bytes);
        assert_eq!(read.len(), 12);
        let mut volume = 0.0;
        for [normal, a, b, c] in &read {
            let by_corners = (*b - *a).cross(*c - *a).normalize();
            assert!((by_corners - *normal).length() < 1e-5);
            volume += (*a - low).dot((*b - low).cross(*c - low)) / 6.0;
        }
        let by_hand = 2000.0 * 100.0 * 200.0 * scale.powi(3);
        assert!((volume / by_hand - 1.0).abs() < 1e-5, "{volume}");
        let lowest = read.iter().flat_map(|own| &own[1..]);
        let lowest = lowest.copied().reduce(DVec3::min).unwrap();
        assert!((lowest - low).length() < 1e-3, "{lowest}");
    }
}

#[test]
fn what_cannot_be_written_is_told() {
    let frame = Frame::new(DVec3::ZERO, DVec3::X, DVec3::Y).unwrap();
    let sound = cuboid([1.0; 3]);
    let beyond = Mesh {
        triangles: vec![[0, 1, 99]],
        ..sound.clone()
    };
    let endless = Mesh {
        positions: vec![DVec3::NAN; sound.positions.len()],
        ..sound
    };
    let damaged = || MeshError::Damaged("X".to_owned());
    let cases = [
        (beyond, damaged()),
        (endless, damaged()),
        (Mesh::default(), MeshError::Empty),
    ];
    for (mesh, error) in cases {
        let items = [item("X", &mesh, &frame)];
        assert_eq!(glb("", &items, 1.0).unwrap_err(), error);
        assert_eq!(stl(&items, 1.0).unwrap_err(), error);
    }
}
