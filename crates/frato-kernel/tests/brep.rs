//! Solids and meshes from a boundary, against volumes derived by hand.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_1_SQRT_2, PI, SQRT_2, TAU};

use frato_geom::brep::{Curve, Edge, EdgeUse, Face, Loop, Piece, Surface};
use frato_geom::{Brep, Cut, DVec3, Frame, Plane};
use frato_kernel::{
    KernelError, MeshQuality, Solid, StepHead, StepPart, from_step, mesh_brep, step_shapes, to_step,
};

/// A STEP file of these solids where they are.
fn step_of<'a>(solids: &[(&'a str, &'a Solid)]) -> frato_kernel::Result<String> {
    let parts = solids.iter().map(|(name, solid)| StepPart {
        name,
        number: "",
        solid,
        frame: &Frame::WORLD,
        like: None,
    });
    to_step(&StepHead::default(), &parts.collect::<Vec<_>>())
}

fn frame(origin: DVec3, x: DVec3, y: DVec3) -> Frame {
    Frame::new(origin, x, y).unwrap()
}

fn brep() -> Brep {
    Brep {
        tolerance: 1e-3,
        ..Brep::default()
    }
}

/// Adds a box as one shell. `outward` is false for a hollow, whose faces look into it.
fn add_box(brep: &mut Brep, corner: DVec3, size: DVec3, outward: bool) -> Vec<u32> {
    // Corner number: 1 for X, 2 for Y, 4 for Z.
    let base = u32::try_from(brep.vertices.len()).unwrap();
    brep.vertices.extend((0..8).map(|n| {
        let far = |bit: i32| f64::from(n / bit % 2);
        corner + size * DVec3::new(far(1), far(2), far(4))
    }));
    // Counter-clockwise seen from outside.
    let sides = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let mut known = BTreeMap::<(u32, u32), u32>::new();
    let mut shell = Vec::new();
    for mut side in sides {
        if !outward {
            side.reverse();
        }
        let side = side.map(|corner| corner + base);
        let point = |index: u32| brep.vertices[index as usize];
        let [a, b, c, _] = side.map(point);
        let surface = Surface::Plane(frame(a, b - a, c - b));
        let uses = (0..4).map(|at| {
            let (from, to) = (side[at], side[(at + 1) % 4]);
            if let Some(edge) = known.get(&(to, from)) {
                return EdgeUse {
                    edge: *edge,
                    forward: false,
                };
            }
            let edge = u32::try_from(brep.edges.len()).unwrap();
            known.insert((from, to), edge);
            brep.edges.push(Edge {
                curve: Curve::Line {
                    origin: brep.vertices[from as usize],
                    direction: brep.vertices[to as usize] - brep.vertices[from as usize],
                },
                range: [0.0, 1.0],
                vertices: [from, to],
            });
            EdgeUse {
                edge,
                forward: true,
            }
        });
        let loops = vec![Loop::Edges(uses.collect())];
        shell.push(u32::try_from(brep.faces.len()).unwrap());
        brep.faces.push(Face {
            surface,
            forward: true,
            loops,
        });
    }
    shell
}

fn boxes(pieces: &[&[(DVec3, DVec3, bool)]]) -> Brep {
    let mut brep = brep();
    for piece in pieces {
        let shells = piece
            .iter()
            .map(|(corner, size, outward)| add_box(&mut brep, *corner, *size, *outward))
            .collect();
        brep.pieces.push(Piece { shells });
    }
    brep
}

fn ring(edge: u32, forward: bool) -> Loop {
    Loop::Edges(vec![EdgeUse { edge, forward }])
}

/// A round body on the Z axis: a base circle of `radius` at height 0, and a side up to `top`.
fn round(radius: f64, side: Surface, top: impl FnOnce(&mut Brep) -> Loop) -> Brep {
    let mut brep = brep();
    brep.vertices.push(DVec3::X * radius);
    brep.edges.push(Edge {
        curve: Curve::Circle {
            frame: Frame::WORLD,
            radius,
        },
        range: [0.0, TAU],
        vertices: [0, 0],
    });
    let upper = top(&mut brep);
    brep.faces.push(Face {
        surface: Surface::Plane(Frame::WORLD),
        forward: false,
        loops: vec![ring(0, false)],
    });
    brep.faces.push(Face {
        surface: side,
        forward: true,
        loops: vec![ring(0, true), upper],
    });
    let shell = vec![0, 1];
    brep.pieces.push(Piece {
        shells: vec![shell],
    });
    brep
}

/// A round post of radius 50 with its end cut along `z = 200 + x`. The cut is an ellipse with its
/// long half axis 50 * sqrt(2) along (1, 0, 1).
fn slanted_post() -> Brep {
    let slope = frame(
        DVec3::Z * 200.0,
        DVec3::new(FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2),
        DVec3::Y,
    );
    let mut post = round(
        50.0,
        Surface::Cylinder {
            frame: Frame::WORLD,
            radius: 50.0,
        },
        |brep| {
            brep.vertices.push(DVec3::new(50.0, 0.0, 250.0));
            brep.edges.push(Edge {
                curve: Curve::Ellipse {
                    frame: slope,
                    radii: [50.0 * SQRT_2, 50.0],
                },
                range: [0.0, TAU],
                vertices: [1, 1],
            });
            ring(1, false)
        },
    );
    post.pieces[0].shells[0].push(2);
    post.faces.push(Face {
        surface: Surface::Plane(slope),
        forward: true,
        loops: vec![ring(1, true)],
    });
    post
}

fn pointed_cone() -> Brep {
    let side = Surface::Cone {
        frame: Frame::WORLD,
        radius: 30.0,
        half_angle: -(30.0f64 / 40.0).atan(),
    };
    round(30.0, side, |brep| {
        brep.vertices.push(DVec3::Z * 40.0);
        Loop::Vertex(1)
    })
}

fn ball() -> Brep {
    Brep {
        faces: vec![Face {
            surface: Surface::Sphere {
                frame: Frame::WORLD,
                radius: 30.0,
            },
            forward: true,
            loops: Vec::new(),
        }],
        pieces: vec![Piece {
            shells: vec![vec![0]],
        }],
        ..brep()
    }
}

#[test]
fn volumes_of_closed_boundaries() {
    let hundred = DVec3::splat(100.0);
    // Its planes meet exactly, but the file gives one point 0.004 mm beside the corner. That
    // needs a repair.
    let mut loose = boxes(&[&[(DVec3::ZERO, hundred, true)]]);
    loose.vertices[7].x += 0.004;
    let cases = [
        ("loose corner", loose, 1_000_000.0),
        // 100^3 with a hollow of 40^3 in its middle.
        (
            "hollow",
            boxes(&[&[
                (DVec3::ZERO, hundred, true),
                (DVec3::splat(30.0), DVec3::splat(40.0), false),
            ]]),
            936_000.0,
        ),
        // 100 * 100 * 100 and 10 * 20 * 30, apart from each other.
        (
            "two pieces",
            boxes(&[
                &[(DVec3::ZERO, hundred, true)],
                &[(DVec3::X * 500.0, DVec3::new(10.0, 20.0, 30.0), true)],
            ]),
            1_006_000.0,
        ),
        // The slope is 200 high in the middle and as much above as below it: pi * 50^2 * 200.
        ("slanted post", slanted_post(), PI * 500_000.0),
        // pi * 30^2 * 40 / 3.
        ("cone", pointed_cone(), PI * 12_000.0),
        // 4 / 3 * pi * 30^3.
        ("ball", ball(), PI * 36_000.0),
    ];
    let mirror = Plane::new(DVec3::new(10.0, 20.0, 30.0), DVec3::new(1.0, 2.0, 3.0)).unwrap();
    let images = cases.iter().map(|(name, brep, volume)| {
        let image = brep.mirrored(&mirror).unwrap();
        (format!("{name} in a mirror"), image, *volume)
    });
    let images: Vec<_> = images.collect();
    let cases = cases.map(|(name, brep, volume)| (name.to_owned(), brep, volume));
    for (name, brep, volume) in cases.into_iter().chain(images) {
        let solid = Solid::from_brep(&brep).unwrap_or_else(|error| panic!("{name}: {error}"));
        solid
            .check()
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let exact = solid.volume().unwrap();
        assert!((exact / volume - 1.0).abs() < 1e-6, "{name}: {exact}");
        let text = step_of(&[("", &solid)]).unwrap();
        let read = from_step(&text).unwrap_or_else(|error| panic!("{name} in STEP: {error}"));
        let read: f64 = read.iter().map(|(_, part)| part.volume().unwrap()).sum();
        assert!((read / volume - 1.0).abs() < 1e-6, "{name} in STEP: {read}");
        // The boundary that a drawing keeps of it makes the same solid, and looks out of the material.
        let kept = step_shapes(&text).unwrap();
        assert_eq!(kept.missing, Vec::<String>::new(), "{name}");
        let kept = kept.shapes.iter();
        let kept = kept.map(|shape| {
            let solid = Solid::from_brep(&shape.brep);
            let solid = solid.unwrap_or_else(|error| panic!("{name} kept: {error}"));
            let skin = mesh_brep(&shape.brep, MeshQuality::Export).unwrap();
            [solid.volume().unwrap(), skin.mesh.enclosed_volume()]
        });
        let [kept, seen] = kept.fold([0.0; 2], |sum, one| [sum[0] + one[0], sum[1] + one[1]]);
        assert!((kept / volume - 1.0).abs() < 1e-6, "{name} kept: {kept}");
        assert!((seen / volume - 1.0).abs() < 0.01, "{name} kept: {seen}");
        // Shown face by face, where nothing turns a face that looks the wrong way.
        let skin = mesh_brep(&brep, MeshQuality::Export).unwrap();
        assert!(skin.missing.is_empty(), "{name}: {:?}", skin.missing);
        let shown = skin.mesh.enclosed_volume();
        assert!((shown / volume - 1.0).abs() < 0.01, "{name}: {shown}");
        // It can be worked on: the parts below and above a plane make up the whole.
        let bounds = solid.bounds().unwrap();
        let middle = bounds.min + bounds.size() * 0.4;
        let parts: f64 = [DVec3::Z, -DVec3::Z]
            .map(|away| {
                let plane = Plane::new(middle, away).unwrap();
                solid.cut(&[Cut::Trim(plane)]).unwrap().volume().unwrap()
            })
            .iter()
            .sum();
        assert!((parts / volume - 1.0).abs() < 1e-6, "{name}: {parts}");
    }
}

#[test]
fn what_is_no_solid_is_shown_as_far_as_possible() {
    let whole = boxes(&[&[(DVec3::ZERO, DVec3::splat(100.0), true)]]);
    let mut open = whole.clone();
    open.faces.pop();
    open.pieces[0].shells[0].pop();
    let mut apart = whole.clone();
    apart.pieces = (0..6)
        .map(|face| Piece {
            shells: vec![vec![face]],
        })
        .collect();
    // Too far for a repair.
    let mut far_corner = whole.clone();
    far_corner.vertices[7].x += 0.01;
    let mut lost_corner = whole.clone();
    lost_corner.vertices[7] = DVec3::splat(f64::NAN);
    let mut wrong_number = whole.clone();
    wrong_number.edges[0].vertices[1] = 99;
    let mut far = whole.clone();
    far.vertices[0].x = 1e12;
    // A corner that would be repaired, on one of 350 boxes. The repair would take too long.
    let row = (0..350).map(|n| (DVec3::X * 200.0 * f64::from(n), DVec3::splat(100.0), true));
    let row: Vec<_> = row.map(|cube| [cube]).collect();
    let row: Vec<&[_]> = row.iter().map(|cube| cube.as_slice()).collect();
    let mut many = boxes(&row);
    many.vertices[7].x += 0.004;
    // Every face at the spoiled corner or edge is lost, the others stay.
    let cases = [
        ("open", open, 5, 0),
        ("every face on its own", apart, 6, 0),
        ("corner too far off", far_corner, 6, 0),
        ("too many faces to repair", many, 2100, 0),
        ("no number", lost_corner, 3, 3),
        ("no such vertex", wrong_number, 4, 2),
        ("out of range", far, 3, 3),
    ];
    for (name, brep, shown, missing) in cases {
        assert!(Solid::from_brep(&brep).is_err(), "{name}");
        let skin = mesh_brep(&brep, MeshQuality::Display).unwrap();
        let mut faces = skin.mesh.triangle_faces.clone();
        faces.dedup();
        assert_eq!(
            (faces.len(), skin.missing.len()),
            (shown, missing),
            "{name}"
        );
    }

    let axis = Brep {
        vertices: whole.vertices[..2].to_vec(),
        edges: whole.edges[..1].to_vec(),
        wires: vec![0],
        ..brep()
    };
    assert!(matches!(
        Solid::from_brep(&axis),
        Err(KernelError::Invalid(_))
    ));
    let lines = mesh_brep(&axis, MeshQuality::Display).unwrap().mesh.edges;
    assert_eq!(lines.len(), 1);
}
