//! Timber joints against values worked out by hand (docs/architecture.md, section 6).
//! Unless a test says otherwise, the beam is 5000 x 120 x 240 mm on X, Y, Z from the origin.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use std::collections::HashMap;
use std::f64::consts::{PI, SQRT_2};
use std::time::Instant;

use frato_geom::{Aabb, Cut, DVec2, DVec3, Frame, Mesh, Plane, Region, Shape};
use frato_kernel::{
    Counts, KernelError, MeshQuality, Solid, StepHead, StepPart, from_step, step_shapes, to_step,
};
use solidcore_ops::body::{Contract, make_box, make_cylinder};
use solidcore_ops::boolean::{BooleanOp, boolean_with, union_all_with};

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

const BEAM: DVec3 = DVec3::new(5000.0, 120.0, 240.0);
const MORTISE: [DVec3; 2] = [
    DVec3::new(2400.0, 40.0, 160.0),
    DVec3::new(2560.0, 80.0, 240.0),
];
const OVERSHOOT: f64 = 10.0;

fn block_in(frame: &Frame, min: DVec3, max: DVec3) -> Shape {
    let origin = frame.point_to_world(min);
    let frame = Frame::new(origin, frame.x(), frame.y()).unwrap();
    Shape::block(frame, max - min).unwrap()
}

fn block(min: DVec3, max: DVec3) -> Shape {
    block_in(&Frame::WORLD, min, max)
}

fn beam() -> Shape {
    block(DVec3::ZERO, BEAM)
}

fn pocket(min: DVec3, max: DVec3) -> Cut {
    Cut::Remove(block(min, max))
}

fn trim(origin: DVec3, normal: DVec3) -> Cut {
    Cut::Trim(Plane::new(origin, normal).unwrap())
}

fn counts(faces: usize, edges: usize, vertices: usize) -> Counts {
    Counts {
        faces,
        edges,
        vertices,
    }
}

fn close(measured: f64, expected: f64, relative: f64) -> bool {
    (measured - expected).abs() <= relative * expected.abs()
}

/// Prints the measured values and holds them to the acceptance limits.
fn expect(case: &str, solid: &Solid, volume: f64, area: Option<f64>, expected: Counts) {
    let measured = (
        solid.volume().unwrap(),
        solid.area().unwrap(),
        solid.counts().unwrap(),
    );
    println!("{case}: {measured:?}");
    assert!(close(measured.0, volume, 1e-7), "{case}: volume {volume}");
    if let Some(area) = area {
        assert!(close(measured.1, area, 1e-7), "{case}: area {area}");
    }
    assert_eq!(measured.2, expected, "{case}");
    assert_eq!(solid.check(), Ok(()), "{case}");
}

/// The same tool ending flush with the beam's faces and reaching past them.
fn flush_and_overshooting(min: DVec3, max: DVec3) -> [(&'static str, Cut); 2] {
    let past = |a: DVec3, b: DVec3, by: f64| DVec3::select(a.cmpeq(b), a + by, a);
    [
        ("flush", pocket(min, max)),
        (
            "overshooting",
            pocket(
                past(min, DVec3::ZERO, -OVERSHOOT),
                past(max, BEAM, OVERSHOOT),
            ),
        ),
    ]
}

fn mortised() -> Solid {
    Solid::build(&beam(), &[pocket(MORTISE[0], MORTISE[1])]).unwrap()
}

#[test]
fn case_1_plain_beam() {
    let solid = Solid::from_shape(&beam()).unwrap();
    expect(
        "1 beam",
        &solid,
        144_000_000.0,
        Some(3_657_600.0),
        counts(6, 12, 8),
    );
    let bounds = solid.bounds().unwrap();
    assert_eq!((bounds.min, bounds.max), (DVec3::ZERO, BEAM));
}

#[test]
fn case_2_blind_mortise() {
    for (how, cut) in flush_and_overshooting(MORTISE[0], MORTISE[1]) {
        let solid = Solid::build(&beam(), &[cut]).unwrap();
        expect(
            &format!("2 blind mortise, {how}"),
            &solid,
            143_488_000.0,
            Some(3_689_600.0),
            counts(11, 24, 16),
        );
    }
}

#[test]
fn case_3_through_mortise() {
    let (min, max) = (
        DVec3::new(2400.0, 40.0, 0.0),
        DVec3::new(2560.0, 80.0, 240.0),
    );
    for (how, cut) in flush_and_overshooting(min, max) {
        let solid = Solid::build(&beam(), &[cut]).unwrap();
        expect(
            &format!("3 through mortise, {how}"),
            &solid,
            142_464_000.0,
            Some(3_740_800.0),
            counts(10, 24, 16),
        );
    }
}

#[test]
fn case_4_end_half_lap() {
    let min = DVec3::new(4880.0, 0.0, 120.0);
    for (how, cut) in flush_and_overshooting(min, BEAM) {
        let solid = Solid::build(&beam(), &[cut]).unwrap();
        expect(
            &format!("4 half lap, {how}"),
            &solid,
            142_272_000.0,
            Some(3_628_800.0),
            counts(8, 18, 12),
        );
    }
}

/// The sides lose 240 * 240 / 2 each, the top 240 * 120, and the end face becomes root 2 longer.
#[test]
fn case_5_end_cut_at_45_degrees() {
    let cut = trim(DVec3::ZERO, DVec3::new(-1.0, 0.0, 1.0));
    let solid = Solid::build(&beam(), &[cut]).unwrap();
    let area = 3_657_600.0 - 57_600.0 - 28_800.0 + 28_800.0 * (SQRT_2 - 1.0);
    expect(
        "5 end cut",
        &solid,
        140_544_000.0,
        Some(area),
        counts(6, 12, 8),
    );
}

fn notches() -> Vec<Cut> {
    (0..50)
        .map(|index| {
            let min = DVec3::new(100.0 + 90.0 * f64::from(index), 40.0, 210.0);
            pocket(min, min + DVec3::new(40.0, 40.0, 30.0 + OVERSHOOT))
        })
        .collect()
}

#[test]
fn case_6_fifty_notches() {
    let start = Instant::now();
    let solid = Solid::build(&beam(), &notches()).unwrap();
    let time = start.elapsed();
    if !cfg!(debug_assertions) {
        assert!(time.as_secs_f64() < 2.0, "{time:?}");
    }
    expect(
        "6 fifty notches",
        &solid,
        141_600_000.0,
        Some(3_897_600.0),
        counts(256, 612, 408),
    );
}

/// The rectangular hole comes from the profile, the round one from a cut.
#[test]
fn case_8_plate_with_holes() {
    let rectangle = |x: f64, y: f64, width: f64, height: f64| {
        vec![
            DVec2::new(x, y),
            DVec2::new(x + width, y),
            DVec2::new(x + width, y + height),
            DVec2::new(x, y + height),
        ]
    };
    let region = Region::new(
        rectangle(0.0, 0.0, 200.0, 100.0),
        vec![rectangle(20.0, 30.0, 60.0, 40.0)],
    )
    .unwrap();
    let plate = Shape::prism(Frame::WORLD, region, 50.0).unwrap();
    for over in [0.0, OVERSHOOT] {
        let frame = Frame::WORLD.moved(DVec3::new(150.0, 50.0, -over)).unwrap();
        let hole = Shape::cylinder(frame, 10.0, 50.0 + 2.0 * over).unwrap();
        let solid = Solid::build(&plate, &[Cut::Remove(hole)]).unwrap();
        let volume = (20_000.0 - 2_400.0 - 100.0 * PI) * 50.0;
        // The two flat holes leave 12 + 12 edges; the round one adds two circles and its seam.
        expect(
            &format!("8 plate, overshoot {over}"),
            &solid,
            volume,
            None,
            counts(11, 27, 18),
        );
    }
}

/// Two pockets of one depth cross in a plate of the shape of an L. They leave one bottom without a seam, and
/// the plate stands the right way round, whichever way the kernel builds it.
#[test]
fn crossing_pockets_in_a_plate_with_a_corner_missing() {
    let corners = [
        (0, 0),
        (400, 0),
        (400, 200),
        (200, 200),
        (200, 400),
        (0, 400),
    ];
    let corners = corners.map(|(x, y): (i32, i32)| DVec2::new(x.into(), y.into()));
    let region = Region::new(corners.to_vec(), Vec::new()).unwrap();
    let plate = Shape::prism(Frame::WORLD, region, 50.0).unwrap();
    let cuts = [
        pocket(DVec3::new(50.0, 90.0, 40.0), DVec3::new(150.0, 110.0, 60.0)),
        pocket(DVec3::new(90.0, 50.0, 40.0), DVec3::new(110.0, 150.0, 60.0)),
    ];
    let solid = Solid::build(&plate, &cuts).unwrap();
    // The cross has two arms of 100 by 20, which share 20 by 20, and twelve sides.
    let volume = 120_000.0 * 50.0 - 3_600.0 * 10.0;
    expect("crossing pockets", &solid, volume, None, counts(21, 54, 36));
}

/// Case 2 for a beam turned 30 degrees about Z, then 40 degrees about X, then moved.
#[test]
fn a_turned_and_moved_beam_gives_the_same_result() {
    let frame = Frame::WORLD
        .rotated(DVec3::ZERO, DVec3::Z, 30f64.to_radians())
        .unwrap()
        .rotated(DVec3::ZERO, DVec3::X, 40f64.to_radians())
        .unwrap()
        .moved(DVec3::new(10_000.0, 5_000.0, 3_000.0))
        .unwrap();
    let cut = Cut::Remove(block_in(&frame, MORTISE[0], MORTISE[1]));
    let turned = Solid::build(&block_in(&frame, DVec3::ZERO, BEAM), &[cut]).unwrap();
    let placed = mortised().placed(&frame).unwrap();
    for (case, solid) in [("2 cut when turned", turned), ("2 turned when cut", placed)] {
        expect(
            case,
            &solid,
            143_488_000.0,
            Some(3_689_600.0),
            counts(11, 24, 16),
        );
        let corners = [0.0, 1.0].into_iter().flat_map(|x| {
            [0.0, 1.0].into_iter().flat_map(move |y| {
                [0.0, 1.0].map(|z| frame.point_to_world(BEAM * DVec3::new(x, y, z)))
            })
        });
        let expected = Aabb::around(corners).unwrap();
        let bounds = solid.bounds().unwrap();
        assert!(bounds.min.abs_diff_eq(expected.min, 1e-6), "{bounds:?}");
        assert!(bounds.max.abs_diff_eq(expected.max, 1e-6), "{bounds:?}");
    }
}

#[test]
fn faces_carry_area_and_outward_plane() {
    let faces = mortised().faces().unwrap();
    let indices: Vec<_> = faces.iter().map(|face| face.index).collect();
    assert_eq!(indices, (0..11).collect::<Vec<u32>>());
    let find = |origin: DVec3, normal: DVec3| {
        let expected = Plane::new(origin, normal).unwrap();
        let mut found = faces.iter().filter(|face| {
            face.plane.is_some_and(|plane| {
                plane.normal().abs_diff_eq(normal, 1e-12)
                    && expected.signed_distance(plane.origin()).abs() < 1e-9
            })
        });
        let area = found.next().unwrap().area;
        assert!(found.next().is_none());
        area
    };
    // The top without the opening, the bottom of the mortise, its wall at x = 2400, the start.
    assert!(close(find(BEAM, DVec3::Z), 593_600.0, 1e-9));
    assert!(close(find(MORTISE[0], DVec3::Z), 6_400.0, 1e-9));
    assert!(close(find(MORTISE[0], DVec3::X), 3_200.0, 1e-9));
    assert!(close(find(DVec3::ZERO, DVec3::NEG_X), 28_800.0, 1e-9));
}

/// One face each of these timbers has an edge that lies by the last digit beyond the end of the patch the kernel keeps
/// for it: then the kernel tells no normal there.
#[test]
fn every_flat_face_has_its_plane() {
    let remove = |origin: [f64; 3], x: [f64; 3], y: [f64; 3], size: [f64; 3]| {
        let frame = Frame::new(origin.into(), x.into(), y.into()).unwrap();
        Cut::Remove(Shape::block(frame, size.into()).unwrap())
    };
    let prism = |origin: [f64; 3], y: f64, outline: &[(f64, f64)]| {
        let frame = Frame::new(origin.into(), DVec3::X, DVec3::Y * y).unwrap();
        let outline = outline.iter().map(|(x, y)| DVec2::new(*x, *y)).collect();
        let region = Region::new(outline, Vec::new()).unwrap();
        Cut::Remove(Shape::prism(frame, region, 689.1085105680694).unwrap())
    };
    // The end of a timber 100 by 160 that meets another one at 40 degrees, as a BTLx file gives it.
    const FAR: f64 = 344.5542552840347;
    let dovetail = vec![
        prism(
            [41.95498168208231, 10.649744500000004, 424.5542552840347],
            -1.0,
            &[
                (322.13413352939597, FAR),
                (-FAR, FAR),
                (-FAR, 54.3508771102309),
                (24.082588317917725, -10.649744499999969),
            ],
        ),
        prism(
            [4.754299500000052, 94.334047, -264.5542552840347],
            1.0,
            &[
                (-289.1153481019638, FAR),
                (-FAR, FAR),
                (-FAR, 55.92656980070626),
                (4.754299499999945, -5.665953000000009),
            ],
        ),
        remove(
            [-179.52022460248634, 313.9438726133326, 40.0],
            [-0.7660444431189781, -0.6427876096865394, 0.0],
            [0.0, 0.0, -1.0],
            [74.278761, 364.5542552840347, 689.1085105680694],
        ),
        prism(
            [0.9774910000000006, 50.0, 424.5542552840347],
            -1.0,
            &[
                (-FAR, -FAR),
                (-248.13785728082806, -FAR),
                (0.9774909999999863, -47.67014399999999),
                (0.9774909999999863, FAR),
                (-FAR, FAR),
            ],
        ),
    ];
    let (t, k) = (10f64.to_radians().tan(), 40f64.to_radians().tan());
    let neck = 80.0 - 80.0 * t;
    let tail = (80.0 - 40.0 * t) * 40.0 * 120.0
        - 120.0 * (neck / 2.0).powi(2) * t * k * k / (1.0 - (t * k).powi(2));

    // The string of a stair with 8 steps of 280 by 180, treads of 45 and risers of 20 let in by 15.
    let slope = [0.8, 0.0, -0.6000000000000001];
    let let_in = |x: f64, z: f64, width: f64, height: f64| {
        remove(
            [x, 15.0, z],
            [0.0, -1.0, 0.0],
            slope,
            [930.0, width, height],
        )
    };
    let treads = [
        (218.00000000000003, 224.0),
        (518.0, 223.99999999999997),
        (818.0, 223.99999999999994),
        (1118.0, 223.99999999999994),
        (1418.0, 223.9999999999999),
        (1718.0, 223.9999999999999),
        (2018.0, 223.9999999999999),
        (2318.0, 223.99999999999977),
    ];
    let risers = [
        (142.0, 55.99999999999999),
        (442.0, 55.99999999999997),
        (742.0, 55.99999999999994),
        (1042.0, 55.99999999999994),
        (1342.0, 55.999999999999886),
        (1642.0, 55.999999999999886),
        (1942.0, 55.999999999999886),
        (2242.0, 55.99999999999977),
    ];
    let string = [
        trim(DVec3::ZERO, -DVec3::from(slope)),
        trim(DVec3::new(2450.0, 0.0, 300.0), slope.into()),
    ];
    let width = |x: f64| if x > 2300.0 { 60.0 } else { 280.0 };
    let treads = treads.map(|(x, z)| let_in(x, z, width(x), 45.0));
    let risers = risers.map(|(x, z)| let_in(x, z, 20.0, 190.0));
    let string = string.into_iter().chain(treads).chain(risers).collect();
    // Both ends lose a triangle, and each riser stands in the tread above it by 10.
    let board = (2450.0 * 300.0 - 300.0 * 225.0) * 50.0;
    let taken = (7.0 * 280.0 + 60.0) * 45.0 + 8.0 * 20.0 * (190.0 - 10.0);

    let cases: [(&str, DVec3, Vec<Cut>, f64); 2] = [
        (
            "dovetail",
            DVec3::new(641.954982, 100.0, 160.0),
            dovetail,
            100.0 * 160.0 * 600.0 + tail,
        ),
        (
            "string",
            DVec3::new(2450.0, 50.0, 300.0),
            string,
            board - taken * 15.0,
        ),
    ];
    for (case, size, cuts, volume) in cases {
        let solid = Solid::build(&block(DVec3::ZERO, size), &cuts).unwrap();
        assert!(close(solid.volume().unwrap(), volume, 1e-7), "{case}");
        let faces = solid.faces().unwrap();
        let planes = faces.iter().map(|face| (face.plane.unwrap(), face.area));
        // Pyramids over the faces from one point fill the solid only if each normal points out.
        let over = planes.map(|(plane, area)| plane.normal().dot(plane.origin()) * area / 3.0);
        assert!(close(over.sum(), volume, 1e-7), "{case}: normals");
    }
}

/// Every triangle side must be met by the same side of another triangle, run the other way.
fn is_closed(mesh: &Mesh) -> bool {
    let key = |index: u32| {
        let point = mesh.positions[index as usize];
        (point * 1e6).round().to_array().map(|value| value as i64)
    };
    let mut sides: HashMap<_, i32> = HashMap::new();
    for [a, b, c] in &mesh.triangles {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            *sides.entry((key(*from), key(*to))).or_default() += 1;
            *sides.entry((key(*to), key(*from))).or_default() -= 1;
        }
    }
    sides.values().all(|balance| *balance == 0)
}

#[test]
fn the_mesh_is_closed_and_encloses_the_volume() {
    for quality in [MeshQuality::Display, MeshQuality::Export] {
        let mesh = mortised().mesh(quality).unwrap();
        assert!(mesh.triangles.len() >= 28, "{}", mesh.triangles.len());
        assert!(is_closed(&mesh));
        assert!(close(mesh.enclosed_volume(), 143_488_000.0, 1e-6));
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        assert_eq!(mesh.edges.len(), 24);
        assert!(mesh.edges.iter().all(|line| line.len() >= 2));
        assert_eq!(mesh.triangle_faces.len(), mesh.triangles.len());
        for face in mortised().faces().unwrap() {
            let plane = face.plane.unwrap();
            let on_face = mesh
                .triangles
                .iter()
                .zip(&mesh.triangle_faces)
                .filter(|(_, owner)| **owner == face.index);
            for (triangle, _) in on_face.clone() {
                for corner in triangle {
                    let corner = *corner as usize;
                    assert!(plane.signed_distance(mesh.positions[corner]).abs() < 1e-6);
                    assert!(mesh.normals[corner].abs_diff_eq(plane.normal(), 1e-9));
                }
            }
            assert!(on_face.count() >= 2);
        }
    }
}

/// The volume of the beam.
const WHOLE: f64 = 144e6;

/// A bore of radius r becomes a prism of n corners on its circle, which has n / 2 r^2 sin(2 pi / n) across. Straight
/// through the beam it is 120 long, at 45 degrees 120 sqrt 2, and one from above ends 90 deep. One is widened to a radius of 30
/// for the first 40, and one ends in a pocket of 200 x 30 x 120.
#[test]
fn whole_bores_get_flat_sides_without_another_cut() {
    let wide = |at: DVec3, x: DVec3, y: DVec3, radius: f64, height: f64| {
        Shape::cylinder(Frame::new(at, x, y).unwrap(), radius, height).unwrap()
    };
    let bore = |at: DVec3, x: DVec3, y: DVec3, height: f64| wide(at, x, y, 20.0, height);
    // Straight into the beam from its side.
    let sideways = |x: f64, z: f64, radius: f64, depth: f64| {
        wide(
            DVec3::new(x, -10.0, z),
            DVec3::Z,
            DVec3::X,
            radius,
            10.0 + depth,
        )
    };
    let slanted = DVec3::new(1.0, 1.0, 0.0).normalize();
    let through = bore(DVec3::new(1000.0, -10.0, 100.0), DVec3::Z, DVec3::X, 140.0);
    let at = DVec3::new(2000.0, 0.0, 120.0) - slanted * 50.0;
    let across = bore(at, DVec3::Z, slanted.cross(DVec3::Z), 300.0);
    let blind = bore(DVec3::new(3000.0, 60.0, 250.0), DVec3::X, -DVec3::Y, 100.0);
    let with = |shapes: &[&Shape]| -> Vec<Cut> {
        let shapes = shapes.iter().copied().cloned();
        shapes.map(Cut::Remove).collect()
    };
    let (stepped, step) = (
        sideways(3500.0, 100.0, 20.0, 130.0),
        sideways(3500.0, 100.0, 30.0, 40.0),
    );
    let into_pocket = sideways(4500.0, 100.0, 20.0, 130.0);
    let bores = [
        (through.clone(), 32),
        (across, 40),
        (blind, 32),
        (stepped, 32),
        (step, 32),
        (into_pocket, 32),
    ];
    let mut cuts = with(&bores.each_ref().map(|(shape, _)| shape));
    cuts.push(pocket(
        DVec3::new(4400.0, -10.0, 40.0),
        DVec3::new(4600.0, 30.0, 160.0),
    ));
    let solid = Solid::build(&beam(), &cuts).unwrap();
    let round = solid.volume().unwrap();
    let (mesh, volume) = solid.with_flat_bores(&bores, round, WHOLE - 720e3).unwrap();
    let section = |n: f64| n / 2.0 * 400.0 * (2.0 * PI / n).sin();
    let lengths = 120.0 + 90.0 + 80.0 + 40.0 * (30.0_f64 / 20.0).powi(2) + 90.0;
    let by_hand = WHOLE - 720e3 - section(32.0) * lengths - section(40.0) * 120.0 * SQRT_2;
    assert!(close(volume, by_hand, 1e-9), "{volume} {by_hand}");
    assert!(close(mesh.enclosed_volume(), by_hand, 1e-9));
    assert!(is_closed(&mesh));
    // Six sides of the beam, those of the bores, the bottoms of the blind one and of the step, and five of the pocket.
    let faces: std::collections::HashSet<u32> = mesh.triangle_faces.iter().copied().collect();
    assert_eq!(faces.len(), 6 + 32 + 40 + 32 + 1 + 65 + 32 + 5);

    // What is more than a hole between two flat faces is not guessed at: a second bore through the first, a pocket
    // that opens it, and one that nobody named. Nor are bores with no face of their own: one within the first that is
    // wider than its flat sides there, or in a pocket, or in a pocket within the first, and a step narrower than the corners.
    let upright = bore(DVec3::new(1000.0, 60.0, -10.0), DVec3::X, DVec3::Y, 300.0);
    let aside = bore(DVec3::new(4000.0, 60.0, -10.0), DVec3::X, DVec3::Y, 300.0);
    let opening = block(
        DVec3::new(990.0, -10.0, 80.0),
        DVec3::new(1010.0, 130.0, 250.0),
    );
    // Its middle lies in the middle of a side of the first, where that is 20 cos (pi / 32) = 19.904 from the axis.
    let turned = PI / 32.0;
    let (x, z) = (10.0 * turned.sin(), 10.0 * turned.cos());
    let within = sideways(1000.0 + x, 100.0 + z, 9.995, 130.0);
    let step = sideways(1000.0, 100.0, 20.05, 40.0);
    let slot = block(
        DVec3::new(995.0, -10.0, 95.0),
        DVec3::new(1005.0, 130.0, 105.0),
    );
    let room = block(
        DVec3::new(3900.0, -10.0, 50.0),
        DVec3::new(4100.0, 130.0, 200.0),
    );
    let lost = sideways(4000.0, 100.0, 20.0, 130.0);
    for (others, named, whole) in [
        (vec![&upright], vec![&through, &upright], WHOLE),
        (vec![&opening], vec![&through], WHOLE - 20.0 * 120.0 * 160.0),
        (vec![&aside], vec![&through], WHOLE),
        (vec![&within], vec![&through, &within], WHOLE),
        (vec![&step], vec![&through, &step], WHOLE),
        (vec![&slot], vec![&through], WHOLE - 10.0 * 120.0 * 10.0),
        (
            vec![&room, &lost],
            vec![&through, &lost],
            WHOLE - 200.0 * 120.0 * 150.0,
        ),
    ] {
        let all: Vec<&Shape> = std::iter::once(&through)
            .chain(others.iter().copied())
            .collect();
        let solid = Solid::build(&beam(), &with(&all)).unwrap();
        let named: Vec<_> = named.into_iter().map(|own| (own.clone(), 32)).collect();
        let volume = solid.volume().unwrap();
        let flat = solid.with_flat_bores(&named, volume, whole);
        assert!(flat.is_err(), "{others:?}");
    }

    // A bore goes on narrower from the bottom of another, turned by half a side. The sides of the wide one are
    // 20 cos(pi / 32) = 19.904 from the axis: corners at 19.8 stay inside, those at 19.95 do not.
    let turned = [(PI / 32.0).cos(), (PI / 32.0).sin()];
    let [x, y] = [
        DVec3::new(turned[0], turned[1], 0.0),
        DVec3::new(-turned[1], turned[0], 0.0),
    ];
    let wide = bore(DVec3::new(1500.0, 60.0, 140.0), DVec3::X, DVec3::Y, 200.0);
    for (radius, fits) in [(19.8, true), (19.95, false)] {
        let frame = Frame::new(DVec3::new(1500.0, 60.0, -10.0), x, y).unwrap();
        let narrow = Shape::cylinder(frame, radius, 200.0).unwrap();
        let solid = Solid::build(&beam(), &with(&[&wide, &narrow])).unwrap();
        let named = [(wide.clone(), 32), (narrow, 32)];
        let made = solid.with_flat_bores(&named, solid.volume().unwrap(), WHOLE);
        assert_eq!(made.is_ok(), fits, "{radius}");
    }
}

#[test]
fn step_and_back_keeps_the_solid() {
    let round = Shape::cylinder(Frame::WORLD, 100.0, 4000.0).unwrap();
    let round = Solid::build(&round, &[round_notch(1)]).unwrap();
    let text = step_of(&[("Pfosten Süd", &mortised()), ("", &round)]).unwrap();
    let read = from_step(&text).unwrap();
    let names: Vec<_> = read.iter().map(|(name, _)| name.as_deref()).collect();
    assert_eq!(names[0], Some("Pfosten Süd"), "{names:?}");
    expect(
        "2 through STEP",
        &read[0].1,
        143_488_000.0,
        Some(3_689_600.0),
        counts(11, 24, 16),
    );
    assert_eq!(read[1].1.counts(), round.counts());
    assert!(close(
        read[1].1.volume().unwrap(),
        round.volume().unwrap(),
        1e-7
    ));
}

/// Two sawn beams of one number, a third with its number but another shape, and one without. The end of the beam at its
/// origin is cut square, so the box of each is 5000 by 120 by 240 at its place; turned a quarter about Z it reaches
/// 120 back along X.
#[test]
fn every_part_of_a_step_file_is_a_product_with_its_place() {
    let (sawn, other) = (mortised(), Solid::from_shape(&beam()).unwrap());
    let moved = Frame::WORLD.moved(DVec3::new(0.0, 500.0, 0.0)).unwrap();
    let turned = Frame::new(DVec3::new(0.0, 0.0, 3000.0), DVec3::Y, DVec3::NEG_X).unwrap();
    let part = |name, number, solid, frame| StepPart {
        name,
        number,
        solid,
        frame,
        like: None,
    };
    let parts = [
        part("Rähm", "7", &sawn, &Frame::WORLD),
        part("Rähm", "7", &sawn, &moved),
        part("Rähm", "7", &other, &turned),
        part("Kerbe", "", &sawn, &turned),
        // The same solid and number under another name is a product of its own.
        part("Stiel", "7", &sawn, &moved),
    ];
    let head = StepHead {
        assembly: "Haus Süd",
        file_name: "haus.step",
        time: "2026-12-24T10:00:00",
        program: "FratoCAD 1",
    };
    let text = to_step(&head, &parts).unwrap();
    // The first text of FILE_NAME is the name, the second the time. Umlauts are escaped by the rules of Part 21.
    assert!(text.contains("FILE_NAME('haus.step','2026-12-24T10:00:00',"));
    let of = |entity: &str| text.matches(&format!("={entity}(")).count();
    assert_eq!(
        of("PRODUCT"),
        5,
        "the assembly, two beams, two of other names"
    );
    assert_eq!(of("NEXT_ASSEMBLY_USAGE_OCCURRENCE"), 5);
    assert_eq!(of("MANIFOLD_SOLID_BREP"), 4);
    // Two solids of number 7 have that number both, and a reader tells them apart by the revision.
    for (id, count) in [
        ("'Haus S", 1),
        ("'7','R", 2),
        ("'Kerbe','Kerbe'", 1),
        ("'7','Stiel'", 1),
    ] {
        assert_eq!(
            text.matches(&format!("=PRODUCT({id}")).count(),
            count,
            "{id}"
        );
    }
    for (revision, count) in [("", 3), ("2", 1), ("3", 1)] {
        let entity = format!("=PRODUCT_DEFINITION_FORMATION('{revision}',");
        assert_eq!(text.matches(&entity).count(), count, "{revision}");
    }

    let read = from_step(&text).unwrap();
    let expected = [
        ("Rähm", DVec3::ZERO, BEAM),
        (
            "Rähm",
            DVec3::new(0.0, 500.0, 0.0),
            DVec3::new(5000.0, 620.0, 240.0),
        ),
        (
            "Rähm",
            DVec3::new(-120.0, 0.0, 3000.0),
            DVec3::new(0.0, 5000.0, 3240.0),
        ),
        (
            "Kerbe",
            DVec3::new(-120.0, 0.0, 3000.0),
            DVec3::new(0.0, 5000.0, 3240.0),
        ),
        (
            "Stiel",
            DVec3::new(0.0, 500.0, 0.0),
            DVec3::new(5000.0, 620.0, 240.0),
        ),
    ];
    assert_eq!(read.len(), expected.len());
    for ((name, solid), (wanted, min, max)) in read.iter().zip(expected) {
        assert_eq!(name.as_deref(), Some(wanted));
        let bounds = solid.bounds().unwrap();
        assert!(bounds.min.abs_diff_eq(min, 1e-6), "{bounds:?}");
        assert!(bounds.max.abs_diff_eq(max, 1e-6), "{bounds:?}");
    }
}

/// A beam of 5000 x 120 x 240 with a pocket near its start and one with the same pocket measured from the end and the
/// other side: turned half round about the middle they are one. Where the pocket is 0.05 off, the list still takes them
/// for equal, but the file keeps both shapes.
#[test]
fn a_part_cut_from_the_other_end_is_the_same_product_in_a_step_file() {
    let low = DVec3::new(300.0, 0.0, 180.0);
    let high = DVec3::new(500.0, 50.0, 240.0);
    let end = DVec3::new(5000.0, 120.0, 0.0);
    let seen = Frame::new(end, DVec3::NEG_X, DVec3::NEG_Y).unwrap();
    let from_end = |off: f64| {
        let (a, b) = (seen.point_to_world(low), seen.point_to_world(high));
        let off = DVec3::X * off;
        Solid::build(&beam(), &[pocket(a.min(b) + off, a.max(b) + off)]).unwrap()
    };
    let one = Solid::build(&beam(), &[pocket(low, high)]).unwrap();
    // It stands askew, so that every digit counts.
    let place = Frame::WORLD
        .moved(DVec3::new(7000.0, -3000.0, 2800.0))
        .unwrap();
    let place = place
        .rotated(DVec3::ZERO, DVec3::ONE.normalize(), 0.7)
        .unwrap();
    for (off, products) in [(0.0, 1), (0.05, 2)] {
        let other = from_end(off);
        let part = |solid, frame, like| StepPart {
            name: "Stiel",
            number: "1",
            solid,
            frame,
            like,
        };
        let parts = [
            part(&one, &Frame::WORLD, None),
            part(&other, &place, Some((0, seen))),
        ];
        let head = StepHead {
            // The drawing may have the name of a number.
            assembly: "1",
            ..StepHead::default()
        };
        let text = to_step(&head, &parts).unwrap();
        assert_eq!(
            text.matches("=PRODUCT('1','Stiel'").count(),
            products,
            "{off}"
        );
        assert_eq!(text.matches("=PRODUCT('1',").count(), products + 1, "{off}");
        let read = from_step(&text).unwrap();
        for ((_, found), (solid, frame)) in read.iter().zip([(&one, Frame::WORLD), (&other, place)])
        {
            let volume = 144_000_000.0 - 200.0 * 50.0 * 60.0;
            assert!(close(found.volume().unwrap(), volume, 1e-9), "{off}");
            let corners = |solid: &Solid| solid.mesh(MeshQuality::default()).unwrap().positions;
            let (found, wanted) = (corners(found), corners(&solid.placed(&frame).unwrap()));
            assert_eq!(found.len(), wanted.len());
            for corner in wanted {
                assert!(
                    found.iter().any(|f| f.distance(corner) < 1e-6),
                    "{off} {corner}"
                );
            }
        }
    }
}

#[test]
fn step_assemblies_come_back_in_place() {
    use solidcore_step::write::product::{ExportBody, ExportProduct, Header, products};
    let (record, _) = solidcore_ops::make_box([0.0; 3], [30.0, 20.0, 10.0])
        .unwrap()
        .to_record()
        .unwrap();
    let product = |name: &str| ExportProduct {
        part_number: String::new(),
        revision: String::new(),
        name: name.into(),
        bodies: Vec::new(),
        children: Vec::new(),
    };
    let mut part = product("Part");
    part.bodies.push(ExportBody {
        name: "Plank".into(),
        record: &record,
        color: None,
        faces: Vec::new(),
        layer: String::new(),
        material: None,
    });
    let mut root = product("House");
    // Rows are the images of the axes, then the movement: once moved, once turned about Z.
    let moved = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [100.0, 200.0, 300.0, 1.0],
    ];
    let turned = [
        [0.0, 1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 50.0, 1.0],
    ];
    root.children = vec![(1, moved, "a".into()), (1, turned, "b".into())];
    let text = products(&[root, part], 0, &Header::default()).unwrap();
    let read = from_step(&text).unwrap();
    assert_eq!(read.len(), 2);
    let expected = [
        (
            DVec3::new(100.0, 200.0, 300.0),
            DVec3::new(130.0, 220.0, 310.0),
        ),
        (DVec3::new(-20.0, 0.0, 50.0), DVec3::new(0.0, 30.0, 60.0)),
    ];
    for ((name, solid), (min, max)) in read.iter().zip(expected) {
        assert_eq!(name.as_deref(), Some("Plank"));
        let bounds = solid.bounds().unwrap();
        assert!(bounds.min.abs_diff_eq(min, 1e-9), "{bounds:?}");
        assert!(bounds.max.abs_diff_eq(max, 1e-9), "{bounds:?}");
    }
}

/// A cube of 100 whose corner is given 0.004 beside the place where its planes meet does not pass as it is and is
/// repaired. It is as large as before, also after it was moved.
#[test]
fn a_loose_corner_in_a_step_file_is_repaired() {
    let place = DVec3::new(1000.0, 0.0, 0.0);
    let cube = Solid::from_shape(&block(DVec3::ZERO, DVec3::splat(100.0))).unwrap();
    let part = StepPart {
        name: "cube",
        number: "",
        solid: &cube,
        frame: &Frame::WORLD.moved(place).unwrap(),
        like: None,
    };
    let text = to_step(&StepHead::default(), &[part]).unwrap();
    let corner = text.split_once("=VERTEX_POINT('',#").unwrap().1;
    let point = corner.split_once(')').unwrap().0;
    let line = format!("\n#{point}=CARTESIAN_POINT('',(");
    let numbers = text.split_once(&line).unwrap().1.split_once(')').unwrap().0;
    let mut numbers = numbers
        .split(',')
        .map(|number| number.parse::<f64>().unwrap());
    let [x, y, z] = [(); 3].map(|()| numbers.next().unwrap());
    // Only the corner goes aside, not the lines that begin there.
    let aside = format!(
        "\n#999999=CARTESIAN_POINT('',({:?},{y:?},{z:?}));",
        x + 0.004
    );
    let loose = text.replacen(
        &format!("VERTEX_POINT('',#{point})"),
        "VERTEX_POINT('',#999999)",
        1,
    );
    let loose = loose.replacen(&line, &(aside + &line), 1);

    let read = from_step(&loose).unwrap();
    let solid = &read[0].1;
    assert!(close(solid.volume().unwrap(), 1e6, 1e-4));
    let bounds = solid.bounds().unwrap();
    assert!(bounds.min.abs_diff_eq(place, 0.01), "{bounds:?}");
    assert!(bounds.max.abs_diff_eq(place + 100.0, 0.01), "{bounds:?}");
}

#[test]
fn unusable_step_files_are_refused() {
    let good = step_of(&[("beam", &mortised())]).unwrap();
    let half = &good[..good.len() / 2];
    let nested = format!(
        "ISO-10303-21;DATA;#1=A({}1{});ENDSEC;END-ISO-10303-21;",
        "(".repeat(100_000),
        ")".repeat(100_000)
    );
    let empty = "ISO-10303-21;HEADER;ENDSEC;DATA;ENDSEC;END-ISO-10303-21;";
    let no_points = good.replace("CARTESIAN_POINT", "CARTESIAN_PAINT");
    let endless = good.replace("5000.0", "1.E400");
    for text in ["", "hello", half, &nested, empty, &no_points, &endless] {
        let start: String = text.chars().take(20).collect();
        assert!(from_step(text).is_err(), "{start:?}");
        // What a drawing reads leaves out what it cannot read, and says so.
        let kept = step_shapes(text).unwrap_or_default();
        assert!(kept.shapes.is_empty(), "{start:?}: {kept:?}");
    }
    for (base, kind, measure, factor) in [
        ("METRE", "LENGTH_UNIT", "LENGTH_MEASURE", "0."),
        ("METRE", "LENGTH_UNIT", "LENGTH_MEASURE", "-25.4"),
        ("METRE", "LENGTH_UNIT", "LENGTH_MEASURE", "1.E400"),
        ("RADIAN", "PLANE_ANGLE_UNIT", "PLANE_ANGLE_MEASURE", "-1."),
    ] {
        let line = good
            .lines()
            .find(|line| line.contains(&format!(".{base}.")))
            .unwrap();
        let (unit, records) = line.split_once('=').unwrap();
        let text = good.replace(
            line,
            &format!(
                "{unit}=(CONVERSION_BASED_UNIT('custom',#900002){kind}()NAMED_UNIT(*));\n\
                 #900001={records}\n#900002={measure}_WITH_UNIT({measure}({factor}),#900001);"
            ),
        );
        let read = step_shapes(&text);
        assert!(
            matches!(read, Err(KernelError::StepUnit(_))),
            "{factor}: {read:?}"
        );
    }
}

/// Removes what lies more than 50 mm from the axis on one side, over 300 mm of the length.
/// `quarter` turns the notch, because the kernel's round face starts at a certain angle.
fn round_notch(quarter: u32) -> Cut {
    let frame = Frame::WORLD
        .rotated(DVec3::ZERO, DVec3::Z, f64::from(quarter) * PI / 2.0)
        .unwrap();
    let min = DVec3::new(50.0, -110.0, 1000.0);
    Cut::Remove(block_in(&frame, min, DVec3::new(110.0, 110.0, 1300.0)))
}

#[test]
fn round_beam_with_a_notch() {
    let beam = Shape::cylinder(Frame::WORLD, 100.0, 4000.0).unwrap();
    // The notch cuts a circle of radius 100 at 50 from its centre: half the opening is 60 degrees.
    let segment = 100.0 * 100.0 * PI / 3.0 - 50.0 * 7_500f64.sqrt();
    let volume = PI * 100.0 * 100.0 * 4000.0 - segment * 300.0;
    let area = 2.0 * PI * 100.0 * (4000.0 + 100.0) - 200.0 * PI / 3.0 * 300.0
        + 2.0 * 7_500f64.sqrt() * 300.0
        + 2.0 * segment;
    for quarter in 0..2 {
        let solid = Solid::build(&beam, &[round_notch(quarter)]).unwrap();
        let measured = (solid.volume().unwrap(), solid.area().unwrap());
        println!(
            "round beam, notch {quarter}: {measured:?} {:?}",
            solid.counts().unwrap()
        );
        assert!(close(measured.0, volume, 1e-7), "volume {volume}");
        assert!(close(measured.1, area, 1e-7), "area {area}");
        // The notch is a segment of 60 degrees on each side, its middle is 4 r sin³ / (3 (2 a - sin 2a)) from the
        // axis. It takes its share of the volume away from the middle of the beam at 2000 to 1150 on this side.
        let (sine, opening) = (0.75f64.sqrt(), 2.0 * PI / 3.0);
        let off = 400.0 * sine.powi(3) / (3.0 * (opening - sine));
        let share = segment * 300.0 / volume;
        let aside = DVec2::from_angle(f64::from(quarter) * PI / 2.0) * -off * share;
        let middle = aside.extend(2000.0 + (2000.0 - 1150.0) * share);
        let found = solid.centroid().unwrap();
        assert!(found.distance(middle) < 1e-4, "{found} instead of {middle}");
        assert_eq!(solid.check(), Ok(()));
        // The wall, two ends, the notch's floor and its two shoulders.
        assert_eq!(solid.counts().unwrap().faces, 6);
        let flat = solid.faces().unwrap();
        assert_eq!(flat.iter().filter(|face| face.plane.is_none()).count(), 1);
        let mesh = solid.mesh(MeshQuality::Export).unwrap();
        assert!(is_closed(&mesh));
        assert!(close(mesh.enclosed_volume(), volume, 1e-2));
        // Both end circles, four straight edges and two arcs, which the seam may halve.
        assert_eq!(mesh.edges.len(), if quarter == 0 { 10 } else { 8 });
    }
}

/// A mortise 160 long and 40 wide, down to 50 mm from the axis of a round beam.
#[test]
fn round_beam_with_a_mortise() {
    let beam = Shape::cylinder(Frame::WORLD, 100.0, 4000.0).unwrap();
    let cut = pocket(
        DVec3::new(50.0, -20.0, 1000.0),
        DVec3::new(110.0, 20.0, 1160.0),
    );
    let solid = Solid::build(&beam, &[cut]).unwrap();
    let opening = 20.0 * 9_600f64.sqrt() + 10_000.0 * 0.2f64.asin() - 50.0 * 40.0;
    let volume = PI * 100.0 * 100.0 * 4000.0 - opening * 160.0;
    let measured = solid.volume().unwrap();
    println!(
        "round beam, mortise: {measured} {:?}",
        solid.counts().unwrap()
    );
    assert!(close(measured, volume, 1e-7), "volume {volume}");
    assert_eq!(solid.counts().unwrap().faces, 8);
    assert_eq!(solid.check(), Ok(()));
}

/// Two upright planes, each `angle` from the beam's axis, that meet above the beam's middle.
fn pointed(angle: f64, tip: f64) -> [Cut; 2] {
    let (sine, cosine) = angle.sin_cos();
    [1.0, -1.0].map(|side| {
        trim(
            DVec3::new(tip, 60.0, 0.0),
            DVec3::new(sine, side * cosine, 0.0),
        )
    })
}

/// The point is 60 mm half wide and 60 / tan(angle) long, so it loses 60 * 60 / tan(angle) * 240.
#[test]
fn end_cut_by_two_planes() {
    for (angle, tip) in [(30.0, 5000.0), (30.0, 4900.0), (60.0, 5000.0)] {
        let angle = f64::to_radians(angle);
        let solid = Solid::build(&beam(), &pointed(angle, tip)).unwrap();
        let length = 60.0 / angle.tan();
        let volume = (tip * 120.0 - 60.0 * length) * 240.0;
        // Top and bottom, start, both sides, and both slanted faces.
        let area = 2.0 * (tip * 120.0 - 60.0 * length)
            + 28_800.0
            + 2.0 * (tip - length) * 240.0
            + 2.0 * 60.0 / angle.sin() * 240.0;
        expect(
            &format!("two planes at {:.0} degrees, tip {tip}", angle.to_degrees()),
            &solid,
            volume,
            Some(area),
            counts(7, 15, 10),
        );
    }
}

/// Shallow planes through the lower edge of the end and, as a taper, through its upper edge.
#[test]
fn shallow_angles() {
    let turned = Frame::WORLD
        .rotated(DVec3::ZERO, DVec3::new(1.0, 2.0, 3.0), 0.7)
        .unwrap();
    for frame in [Frame::WORLD, turned] {
        let beam = block_in(&frame, DVec3::ZERO, BEAM);
        for degrees in [0.001, 0.01, 0.1, 0.4, 0.5, 0.6, 1.0, 2.5, 9.9, 10.0, 10.1] {
            let angle = f64::to_radians(degrees);
            let (sine, cosine) = angle.sin_cos();
            let mut cases = vec![(BEAM.x, 0.0, DVec3::new(cosine, 0.0, sine), 240.0)];
            if 5000.0 * angle.tan() < 240.0 {
                cases.push((0.0, BEAM.z, DVec3::new(sine, 0.0, cosine), 5000.0));
            }
            for (x, z, normal, length) in cases {
                let through = frame.point_to_world(DVec3::new(x, 0.0, z));
                let cut = trim(through, frame.vector_to_world(normal));
                let solid = Solid::build(&beam, &[cut]).unwrap();
                let removed = length * length * angle.tan() / 2.0 * 120.0;
                let lost = 144_000_000.0 - solid.volume().unwrap();
                assert!(
                    (lost - removed).abs() < 1e-4,
                    "{degrees} degrees: {lost} instead of {removed}"
                );
                // Each plane starts in an edge and replaces a whole face.
                assert_eq!(
                    solid.counts().unwrap(),
                    counts(6, 12, 8),
                    "{degrees} degrees"
                );
                assert_eq!(solid.check(), Ok(()), "{degrees} degrees");
            }
        }
    }
}

/// Two neighbouring pockets and a lap whose faces miss each other and the beam by `offset`.
fn offset_joints(offset: f64) -> [(Vec<Cut>, f64); 2] {
    let second = DVec3::new(MORTISE[1].x + offset, 40.0, 160.0);
    [
        (
            vec![
                pocket(MORTISE[0], MORTISE[1]),
                pocket(second, DVec3::new(2700.0, 80.0, 240.0 + offset)),
            ],
            300.0 * 40.0 * 80.0,
        ),
        (
            vec![pocket(
                DVec3::new(4880.0, offset, 120.0),
                BEAM + DVec3::new(offset, -offset, offset),
            )],
            120.0 * 120.0 * 120.0,
        ),
    ]
}

/// Rounding leaves faces that should coincide a little apart.
#[test]
fn nearly_coincident_faces() {
    for size in [0.0, 1e-12, 1e-9, 5e-9, 1e-8, 1e-7, 1e-6, 1e-5, 3e-5, 1e-4] {
        for offset in [size, -size] {
            for (cuts, removed) in offset_joints(offset) {
                let solid = Solid::build(&beam(), &cuts).unwrap();
                let lost = 144_000_000.0 - solid.volume().unwrap();
                // No face is larger than 120 x 240.
                let allowed = 3.0 * 28_800.0 * size.max(1e-9);
                assert!(
                    (lost - removed).abs() <= allowed,
                    "offset {offset}: {lost} instead of {removed}"
                );
                assert_eq!(solid.check(), Ok(()), "offset {offset}");
            }
        }
    }
}

#[test]
#[ignore = "SolidCore refuses faces 1.5e-5 to 2e-5 mm apart with a bare status 1001"]
fn faces_as_far_apart_as_twice_the_tolerance() {
    for offset in [1.5e-5, 1.8e-5, 2e-5] {
        for (cuts, removed) in offset_joints(offset) {
            let solid = Solid::build(&beam(), &cuts).unwrap();
            let lost = 144_000_000.0 - solid.volume().unwrap();
            assert!((lost - removed).abs() <= 3.0 * 28_800.0 * offset);
        }
    }
}

#[test]
#[ignore = "SolidCore returns a solid that fails its own full check"]
fn pockets_overlapping_by_twice_the_tolerance() {
    let frame = Frame::WORLD
        .rotated(DVec3::ZERO, DVec3::new(1.0, 2.0, 3.0), 0.7)
        .unwrap();
    let cuts = [(2400.0, 2560.0), (2560.0 - 2e-5, 2700.0)].map(|(start, end)| {
        let min = DVec3::new(start, 40.0, 160.0);
        Cut::Remove(block_in(&frame, min, DVec3::new(end, 80.0, 250.0)))
    });
    let solid = Solid::build(&block_in(&frame, DVec3::ZERO, BEAM), &cuts).unwrap();
    assert!(close(solid.volume().unwrap(), 143_040_000.0, 1e-7));
    assert_eq!(solid.check(), Ok(()));
}

/// A hole through a cube of 100, with a tool that begins at `start` and has its seam turned by `turn`.
fn drill(start: DVec3, direction: DVec3, radius: f64, length: f64, turn: f64) -> Cut {
    let x = direction.cross(DVec3::Y).normalize();
    let frame = Frame::new(start, x, direction.cross(x))
        .and_then(|frame| frame.rotated(start, direction, turn))
        .unwrap();
    Cut::Remove(Shape::cylinder(frame, radius, length).unwrap())
}

#[test]
#[ignore = "SolidCore overlooks that two holes cross if both have tools of 10 m"]
fn crossing_holes_with_long_tools() {
    let cube = block(DVec3::ZERO, DVec3::splat(100.0));
    let volume = |length: f64, turn: f64| {
        let down = DVec3::new(40.0, 50.0, 120.0);
        let along = DVec3::new(120.0, 75.0, 50.0);
        let cuts = [
            drill(down, DVec3::NEG_Z, 15.0, length, turn),
            drill(along, DVec3::NEG_X, 12.5, length, 0.0),
        ];
        Solid::build(&cube, &cuts).unwrap().volume().unwrap()
    };
    for eighth in 0..8 {
        let turn = f64::from(eighth) * PI / 4.0;
        let (short, long) = (volume(140.0, turn), volume(1.0e4, turn));
        assert!((short - long).abs() < 0.1, "{turn}: {short} {long}");
    }
}

#[test]
#[ignore = "a hole whose tool was 2 m long fails the full check of SolidCore after STEP"]
fn a_slanting_hole_with_a_long_tool_through_step() {
    let cube = block(DVec3::ZERO, DVec3::splat(100.0));
    let way = DVec3::new(-0.5, 0.0, -0.75_f64.sqrt());
    let is_sound = |beyond: f64, eighth: i32| {
        let start = DVec3::splat(50.0) - way * beyond;
        let turn = f64::from(eighth) * PI / 4.0;
        let hole = drill(start, way, 4.0, 2.0 * beyond, turn);
        let solid = Solid::build(&cube, &[hole]).unwrap();
        let back = from_step(&step_of(&[("cube", &solid)]).unwrap()).unwrap();
        back[0].1.check().is_ok()
    };
    for beyond in [120.0, 1000.0] {
        let bad: Vec<i32> = (0..8).filter(|turn| !is_sound(beyond, *turn)).collect();
        assert!(
            bad.is_empty(),
            "tool {beyond} to either side, turns {bad:?}"
        );
    }
}

/// A long timber of 80 x 200 with a hole into the end at x = 0: how long, by how many degrees the end slants, the way
/// of the hole off the axis to y and z, where its axis meets the end, its diameter.
type HoleIntoEnd = (f64, f64, [f64; 2], [f64; 2], f64);

/// The screws at a trimmer go in like the first two: square but for the rounding of a roof that is turned in space.
const HOLES_INTO_ENDS: [HoleIntoEnd; 8] = [
    (8606.7, 0.0, [1e-7, 1e-7], [40.0, 24.0], 5.5),
    (8606.7, 0.0, [3e-7, -2e-7], [40.0, 176.0], 5.5),
    (8606.7, 0.0, [1e-4, 1e-4], [20.0, 20.0], 30.0),
    (13000.0, 0.0, [1e-2, 1e-2], [20.0, 20.0], 16.0),
    (13000.0, 10.0, [0.0, 0.0], [25.0, 30.0], 24.0),
    (8606.7, 38.0, [0.05, 0.02], [30.0, 40.0], 16.0),
    (13000.0, 52.0, [0.0, 0.0], [20.0, 24.0], 8.0),
    (13000.0, 80.0, [0.02, 0.0], [20.0, 20.0], 3.0),
];

/// SolidCore moves a long timber to its middle and back and then rounds the mouth of the hole as if it lay metres away.
/// The kernel was not able to read these solids: no list, no sheet, no file.
#[test]
fn a_hole_into_the_end_of_a_long_timber_can_be_read() {
    let depth = 120.0;
    for yaw in [0.0, 23.0, 90.0_f64] {
        // The timber in the house. The hole is known there and is brought into the timber, as joints are.
        let house = Frame::WORLD
            .rotated(DVec3::ZERO, DVec3::Y, -38.0_f64.to_radians())
            .and_then(|frame| frame.rotated(DVec3::ZERO, DVec3::Z, yaw.to_radians()))
            .and_then(|frame| frame.moved(DVec3::new(3412.5, 1166.0, 3616.9)))
            .unwrap();
        for case in HOLES_INTO_ENDS {
            let (length, slant, off, at, diameter) = case;
            let slant = slant.to_radians();
            let mouth = house.point_to_world(DVec3::new(0.0, at[0], at[1]));
            let way = house.vector_to_world(DVec3::new(1.0, off[0], off[1]).normalize());
            let (mouth, way) = (house.point_to_local(mouth), house.vector_to_local(way));
            let mut cuts = Vec::new();
            let mut ahead = 0.0;
            if slant > 0.0 {
                ahead = 1200.0;
                cuts.push(trim(mouth, DVec3::new(-slant.cos(), 0.0, slant.sin())));
            }
            let before = 60.0;
            cuts.push(drill(
                mouth - way * before,
                way,
                diameter / 2.0,
                before + depth,
                0.0,
            ));
            let blank = block(
                DVec3::new(-ahead, 0.0, 0.0),
                DVec3::new(length, 80.0, 200.0),
            );
            let solid = Solid::build(&blank, &cuts).unwrap();
            // The end passes x = 0 at the height of the hole and lies (100 - z) tan(slant) further in at half the height,
            // the mean of all heights. A round hole between a slanting mouth and a square floor is as long as its axis.
            let timber = 16_000.0 * (length - (100.0 - at[1]) * slant.tan());
            let expected = timber - PI * diameter * diameter / 4.0 * depth;
            let volume = solid.volume().unwrap();
            assert!(
                (volume - expected).abs() < 0.5,
                "{yaw} {case:?}: {volume} {expected}"
            );
            // Where it is: the middle of its floor, and that of its mouth, which is what the end lacks of its rectangle.
            let faces = solid.faces().unwrap();
            let middle_of = |normal: DVec3| {
                let mut found = faces
                    .iter()
                    .filter_map(|face| Some((face.area, face.plane?)));
                let (area, plane) = found
                    .find(|(_, plane)| plane.normal().dot(normal) > 1.0 - 1e-9)
                    .unwrap();
                (area, plane.origin())
            };
            let floor = faces
                .iter()
                .filter_map(|face| Some((face.area, face.plane?.origin())));
            let round = PI * diameter * diameter / 4.0;
            let floor = floor.filter(|(area, _)| (area - round).abs() < 1e-6 * round);
            let nearest = floor
                .map(|(_, at)| at.distance(mouth + way * depth))
                .fold(f64::MAX, f64::min);
            assert!(nearest < 1e-4, "{yaw} {case:?}: the floor is {nearest} off");
            let (left, middle) = middle_of(DVec3::new(-slant.cos(), 0.0, slant.sin()));
            let whole = 16_000.0 / slant.cos();
            let whole_middle = DVec3::new((100.0 - at[1]) * slant.tan(), 40.0, 100.0);
            let open = (whole_middle * whole - middle * left) / (whole - left);
            assert!(
                open.distance(mouth) < 0.01,
                "{yaw} {case:?}: the mouth is at {open}, not {mouth}"
            );
            assert_eq!(solid.check(), Ok(()), "{yaw} {case:?}");
            assert!(
                solid.boundary().is_ok(),
                "{yaw} {case:?}: {:?}",
                solid.boundary().err()
            );
        }
    }
}

#[test]
#[ignore = "SolidCore cannot read a long timber with a hole that is not quite square to its end"]
fn a_hole_into_the_end_of_a_long_timber_without_our_help() {
    let is_read = |length: f64| {
        let timber = make_box([0.0; 3], [length, 80.0, 200.0]).unwrap();
        let bore = make_cylinder([0.0; 3], 15.0, 180.0).unwrap();
        let way = DVec3::new(1.0, 1e-4, 1e-4).normalize();
        let frame = Frame::new(
            DVec3::new(0.0, 20.0, 20.0) - way * 60.0,
            way.cross(DVec3::Y),
            DVec3::Y,
        )
        .unwrap();
        let row = |v: DVec3, last: f64| [v.x, v.y, v.z, last];
        let across = way.cross(frame.x());
        let rows = [
            row(frame.x(), 0.0),
            row(across, 0.0),
            row(way, 0.0),
            row(frame.origin(), 1.0),
        ];
        bore.transform(&rows).unwrap();
        let rest = boolean_with(timber, bore, BooleanOp::Subtract, Contract::Proved);
        rest.unwrap().unwrap().to_record().is_ok()
    };
    let refused: Vec<f64> = (1..=26)
        .map(|half| 500.0 * f64::from(half))
        .filter(|length| !is_read(*length))
        .collect();
    assert_eq!(refused, Vec::<f64>::new());
}

/// A row of bores of 14 at 40 degrees through a beam 240 high, 150 apart: around each is a box that overlaps those of
/// the next ones, and the bores are apart. `off` is how far their axes lie beside one plane. Their seams point across it:
/// with seams along it the union of SolidCore keeps them all.
fn slanting_row(off: f64) -> Vec<Cut> {
    let way = DVec3::new(
        40.0_f64.to_radians().sin(),
        0.0,
        -40.0_f64.to_radians().cos(),
    );
    let length = 240.0 / -way.z + 60.0;
    let bore = |(at, aside): (usize, f64)| {
        let top = DVec3::new(500.0 + 150.0 * at as f64, 60.0 + aside * off, 240.0);
        let frame = Frame::new(top - way * 30.0, DVec3::Y, way.cross(DVec3::Y)).unwrap();
        Cut::Remove(Shape::cylinder(frame, 7.0, length).unwrap())
    };
    [0.3, -0.9, 0.6, -0.2]
        .into_iter()
        .enumerate()
        .map(bore)
        .collect()
}

const ROUNDINGS: [f64; 3] = [0.0, 1e-10, 1e-9];

/// Timbers some hundred metres from the origin have cuts that are rounded by 1e-11 mm and more.
#[test]
fn a_row_of_slanting_bores_keeps_every_bore() {
    let one = PI * 49.0 * 240.0 / 40.0_f64.to_radians().cos();
    for off in ROUNDINGS {
        let solid = Solid::build(&beam(), &slanting_row(off)).unwrap();
        let taken = 5000.0 * 120.0 * 240.0 - solid.volume().unwrap();
        assert!(close(taken, 4.0 * one, 1e-6), "{off:e}: {}", taken / one);
    }
}

#[test]
#[ignore = "SolidCore loses bores of a row whose axes lie a rounding beside one plane"]
fn bores_that_are_apart_are_all_there_when_they_are_united() {
    let lost: Vec<f64> = ROUNDINGS
        .into_iter()
        .filter(|off| {
            let row = slanting_row(*off);
            let bores = row.iter().map(|cut| match cut {
                Cut::Remove(Shape::Cylinder {
                    frame,
                    radius,
                    height,
                }) => {
                    let bore = make_cylinder([0.0; 3], *radius, *height).unwrap();
                    let row = |v: DVec3, last: f64| [v.x, v.y, v.z, last];
                    let [x, y, z] = [frame.x(), frame.y(), frame.z()].map(|axis| row(axis, 0.0));
                    bore.transform(&[x, y, z, row(frame.origin(), 1.0)])
                        .unwrap();
                    bore
                }
                other => panic!("{other:?}"),
            });
            let bores: Vec<_> = bores.collect();
            let single: f64 = bores.iter().map(|bore| bore.volume(1e-8).unwrap()).sum();
            let united = union_all_with(bores, Contract::Proved).unwrap();
            !close(united.volume(1e-8).unwrap(), single, 1e-6)
        })
        .collect();
    assert_eq!(lost, Vec::<f64>::new());
}

/// Two pockets that share one upright edge leave wood that touches itself there. The kernel refuses it until it is made
/// anew: right in size, sound, and fit for more cuts.
#[test]
fn pockets_that_touch_along_an_edge() {
    let touching = [
        pocket(MORTISE[0], MORTISE[1]),
        pocket(
            DVec3::new(2560.0, 80.0, 160.0),
            DVec3::new(2700.0, 100.0, 240.0),
        ),
    ];
    let solid = Solid::build(&beam(), &touching).unwrap();
    let volume = 144_000_000.0 - 512_000.0 - 140.0 * 20.0 * 80.0;
    assert!(close(solid.volume().unwrap(), volume, 1e-7));
    assert_eq!(solid.check(), Ok(()));
    let mesh = solid.mesh(MeshQuality::Display).unwrap();
    assert!(close(mesh.enclosed_volume(), volume, 1e-7));
    let shorter = solid
        .cut(&[trim(DVec3::new(4000.0, 0.0, 0.0), DVec3::X)])
        .unwrap();
    let volume = volume - 1000.0 * 28_800.0;
    assert!(close(shorter.volume().unwrap(), volume, 1e-7));
}

/// What a plane removes and what it leaves add up to the whole, wherever it passes.
#[test]
fn both_sides_of_a_plane_make_the_whole() {
    let whole = mortised();
    for step in 0..24 {
        let turn = f64::from(step);
        let normal = DVec3::new((turn * 0.7).cos(), (turn * 1.3).sin(), (turn * 0.4).cos());
        let through = DVec3::new(2300.0 + 15.0 * turn, 55.0, 170.0);
        let side = |normal| {
            let part = whole.cut(&[trim(through, normal)]).unwrap();
            assert_eq!(part.check(), Ok(()), "step {step}");
            part.volume().unwrap()
        };
        let sum = side(normal) + side(-normal);
        assert!(close(sum, 143_488_000.0, 1e-7), "step {step}: {sum}");
    }
}

#[test]
fn a_cut_that_misses_changes_nothing() {
    let solid = mortised();
    let cuts = [
        pocket(DVec3::new(0.0, 200.0, 0.0), DVec3::new(100.0, 300.0, 100.0)),
        // Against the side, against the top, along an edge, and inside the open mortise.
        pocket(DVec3::new(0.0, 120.0, 0.0), DVec3::new(100.0, 220.0, 100.0)),
        pocket(DVec3::new(0.0, 0.0, 240.0), DVec3::new(100.0, 120.0, 300.0)),
        pocket(
            DVec3::new(0.0, 120.0, 240.0),
            DVec3::new(100.0, 220.0, 300.0),
        ),
        pocket(MORTISE[0], MORTISE[1]),
        pocket(MORTISE[0] + 5.0, MORTISE[1] - 5.0),
        trim(BEAM, DVec3::X),
        trim(DVec3::ZERO, DVec3::NEG_Z),
        trim(DVec3::new(6000.0, 0.0, 0.0), DVec3::new(1.0, 0.0, 1.0)),
    ];
    for (index, cut) in cuts.iter().enumerate() {
        let after = solid.cut(std::slice::from_ref(cut)).unwrap();
        expect(
            &format!("missed cut {index}"),
            &after,
            143_488_000.0,
            Some(3_689_600.0),
            counts(11, 24, 16),
        );
    }
    assert_eq!(solid.cut(&[]).unwrap().counts(), solid.counts());
}

/// The boxes of a turned beam and a tool lying against its side do overlap.
#[test]
fn a_tool_against_a_turned_beam_changes_nothing() {
    let frame = Frame::WORLD
        .rotated(DVec3::ZERO, DVec3::new(1.0, 2.0, 3.0), 0.7)
        .unwrap();
    let solid = Solid::from_shape(&block_in(&frame, DVec3::ZERO, BEAM)).unwrap();
    let beside = [
        (
            DVec3::new(1000.0, 120.0, 50.0),
            DVec3::new(1200.0, 220.0, 150.0),
        ),
        (
            DVec3::new(1000.0, 130.0, 50.0),
            DVec3::new(1200.0, 220.0, 150.0),
        ),
        (
            DVec3::new(1000.0, 120.0, 240.0),
            DVec3::new(1200.0, 220.0, 350.0),
        ),
    ];
    for (min, max) in beside {
        let cut = Cut::Remove(block_in(&frame, min, max));
        expect(
            "tool beside a turned beam",
            &solid.cut(&[cut]).unwrap(),
            144_000_000.0,
            Some(3_657_600.0),
            counts(6, 12, 8),
        );
    }
}

#[test]
fn a_cut_that_leaves_nothing_is_an_error_of_its_own() {
    let harmless = pocket(MORTISE[0], MORTISE[1]);
    let all = [
        Cut::Remove(beam()),
        pocket(DVec3::splat(-10.0), BEAM + 10.0),
        trim(DVec3::ZERO, DVec3::X),
        trim(DVec3::new(-5.0, 0.0, 0.0), DVec3::X),
    ];
    for cut in all {
        let result = Solid::build(&beam(), &[harmless.clone(), cut]);
        assert_eq!(result.unwrap_err(), KernelError::NothingLeft { index: 1 });
    }
}

/// A slot through the whole section leaves two pieces in one solid.
#[test]
fn a_cut_may_part_the_beam() {
    let slot = pocket(
        DVec3::new(2000.0, -10.0, -10.0),
        DVec3::new(2100.0, 130.0, 250.0),
    );
    let solid = Solid::build(&beam(), &[slot, pocket(MORTISE[0], MORTISE[1])]).unwrap();
    assert_eq!(solid.check(), Ok(()));
    assert!(close(
        solid.volume().unwrap(),
        144_000_000.0 - 2_880_000.0 - 512_000.0,
        1e-7
    ));
    assert_eq!(solid.counts().unwrap(), counts(17, 36, 24));
    let read = from_step(&step_of(&[("parted", &solid)]).unwrap()).unwrap();
    assert_eq!(read.len(), 2, "STEP knows only connected solids");
}

#[test]
fn hostile_sizes_are_refused() {
    let bad = [
        0.0,
        -0.0,
        -1.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        f64::MAX,
        1e8,
    ];
    let region = || Region::rectangle(10.0, 10.0).unwrap();
    for value in bad {
        // The constructors refuse these; the fields are public, so the kernel must as well.
        let shapes = [
            Shape::Block {
                frame: Frame::WORLD,
                size: DVec3::new(value, 1.0, 1.0),
            },
            Shape::Block {
                frame: Frame::WORLD,
                size: DVec3::new(1.0, 1.0, value),
            },
            Shape::Prism {
                frame: Frame::WORLD,
                region: region(),
                height: value,
            },
            Shape::Cylinder {
                frame: Frame::WORLD,
                radius: value,
                height: 1.0,
            },
            Shape::Cylinder {
                frame: Frame::WORLD,
                radius: 1.0,
                height: value,
            },
        ];
        for shape in shapes {
            assert!(Solid::from_shape(&shape).is_err(), "{shape:?}");
            let result = Solid::build(&beam(), &[Cut::Remove(shape)]);
            assert!(
                matches!(result, Err(KernelError::Cut { index: 0, .. })),
                "{result:?}"
            );
        }
    }
    let far = Frame::WORLD.moved(DVec3::splat(1e300)).unwrap();
    assert!(Solid::from_shape(&block_in(&far, DVec3::ZERO, BEAM)).is_err());
    assert!(mortised().placed(&far).is_err());
    for (normal, misses) in [(DVec3::ONE, true), (DVec3::NEG_ONE, false)] {
        let distant = trim(DVec3::splat(f64::MAX), normal);
        assert_eq!(mortised().cut(&[distant]).is_ok(), misses);
    }
    let wide = Region::rectangle(1e200, 1e200).unwrap();
    let wide = Shape::prism(Frame::WORLD, wide, 1.0).unwrap();
    assert!(Solid::from_shape(&wide).is_err());
}

/// Below a few times its tolerance the kernel makes bodies without faces and reports no error.
#[test]
fn sizes_below_a_micrometre_are_refused() {
    for size in [f64::MIN_POSITIVE, 1e-12, 1e-6, 1e-5, 2e-5, 1e-4, 9e-4] {
        let cube = Shape::block(Frame::WORLD, DVec3::splat(size)).unwrap();
        let result = Solid::from_shape(&cube);
        assert_eq!(result.unwrap_err(), KernelError::OutOfRange("length"));
    }
    for size in [1e-3, 1e-2] {
        let cube = Shape::block(Frame::WORLD, DVec3::splat(size)).unwrap();
        let solid = Solid::from_shape(&cube).unwrap();
        assert!(close(solid.volume().unwrap(), size.powi(3), 1e-7));
        assert_eq!(solid.counts().unwrap(), counts(6, 12, 8));
    }
}

/// A groove of 100 x 40 mm is there or not, but never half there.
#[test]
fn very_shallow_grooves() {
    for (depth, cuts) in [(1e-9, false), (2e-5, false), (2e-4, true), (1e-3, true)] {
        let min = DVec3::new(1000.0, 40.0, 240.0 - depth);
        let groove = pocket(min, min + DVec3::new(100.0, 40.0, 10.0));
        let solid = Solid::build(&beam(), &[groove]).unwrap();
        let lost = 144_000_000.0 - solid.volume().unwrap();
        let expected = if cuts { 4000.0 * depth } else { 0.0 };
        assert!((lost - expected).abs() < 1e-6, "{depth}: {lost}");
        assert_eq!(solid.check(), Ok(()));
    }
}

#[test]
fn a_solid_says_which_pieces_it_consists_of() {
    // 120 x 240 in section. A slot of 100 right through leaves 2000 and 2900 of the 5000. Two pockets of
    // half the height, side by side, one from below and one from above, leave two pieces that only touch
    // in the line between them, each 2000 long and for another 500 half as high. A hollow and a slot not quite
    // through leave one.
    let through = |x: [f64; 2], z: [f64; 2]| {
        let min = DVec3::new(x[0], -OVERSHOOT, z[0]);
        pocket(min, DVec3::new(x[1], 120.0 + OVERSHOOT, z[1]))
    };
    let section = 120.0 * 240.0;
    let hollow = pocket(
        DVec3::new(1000.0, 40.0, 40.0),
        DVec3::new(1100.0, 80.0, 80.0),
    );
    let cases = [
        (
            vec![through([2000.0, 2100.0], [-10.0, 250.0])],
            vec![2000.0 * section, 2900.0 * section],
        ),
        (
            vec![
                through([2000.0, 2500.0], [-10.0, 120.0]),
                through([2500.0, 3000.0], [120.0, 250.0]),
            ],
            vec![2250.0 * section; 2],
        ),
        (
            vec![through([2000.0, 2100.0], [-10.0, 239.0]), hollow],
            vec![4900.0 * section + 100.0 * 120.0 - 100.0 * 40.0 * 40.0],
        ),
    ];
    for (cuts, expected) in cases {
        let solid = Solid::build(&beam(), &cuts).unwrap();
        let mut pieces = solid.pieces().unwrap();
        let start = |piece: &Solid| piece.bounds().unwrap().min.x;
        pieces.sort_by(|a, b| start(a).total_cmp(&start(b)));
        let volumes: Vec<f64> = pieces.iter().map(|p| p.volume().unwrap()).collect();
        assert_eq!(volumes.len(), expected.len(), "{volumes:?}");
        for (volume, expected) in volumes.iter().zip(&expected) {
            assert!(
                close(*volume, *expected, 1e-6),
                "{volume} instead of {expected}"
            );
        }
    }
}

/// The kernel refuses the first two and takes the other sheet for what is shared in the third, if it is asked once.
#[test]
fn sheets_out_of_line_by_a_hair_still_share_what_they_share() {
    let sheet = |corners: [(f64, f64); 4], thickness: f64| {
        let corners = corners.map(|(x, y)| DVec2::new(x, y));
        let region = Region::new(corners.to_vec(), Vec::new()).unwrap();
        Solid::from_shape(&Shape::prism(Frame::WORLD, region, thickness).unwrap()).unwrap()
    };
    let far = 624.99999;
    let cases = [
        (
            sheet(
                [(0.0, 800.00001), (-1e-5, 0.0), (far, 1e-5), (625.0, 800.0)],
                12.5,
            ),
            sheet(
                [(2500.0, 0.0), (2500.0, 8000.0), (0.0, 8000.0), (0.0, 0.0)],
                0.2,
            ),
            625.0 * 800.0 * 0.2,
        ),
        (
            sheet(
                [
                    (1e-5, 1250.0),
                    (0.0, 0.0),
                    (2500.00001, 0.0),
                    (2500.00001, 1250.0),
                ],
                18.0,
            ),
            sheet(
                [(12000.0, 0.0), (12000.0, 8000.0), (0.0, 8000.0), (0.0, 0.0)],
                12.5,
            ),
            2500.0 * 1250.0 * 12.5,
        ),
        (
            sheet(
                [
                    (far, 1249.99999),
                    (0.0, 1250.00001),
                    (-1e-5, 0.0),
                    (far, 1e-5),
                ],
                12.5,
            ),
            sheet(
                [(12000.0, 1250.0), (0.0, 1250.0), (0.0, 0.0), (12000.0, 0.0)],
                12.5,
            ),
            625.0 * 1250.0 * 12.5,
        ),
    ];
    for (first, second, volume) in cases {
        let shared = first.common(&second, &Frame::WORLD).unwrap().unwrap();
        assert!(
            (shared.volume / volume - 1.0).abs() < 1e-7,
            "{} for {volume}",
            shared.volume
        );
    }
}
