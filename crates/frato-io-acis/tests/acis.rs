//! Streams built here in the form that cadwork writes, read back and measured.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

mod writer;

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::time::{Duration, Instant};

use frato_geom::brep::Surface;
use frato_geom::{Cut, DVec3, Plane};
use frato_io_acis::{AcisBody, AcisError, AcisModel, read};
use frato_kernel::{MeshQuality, Solid, mesh_brep};
use writer::{
    END, ENDLESS, F, KEY, Names, Numbers, PLANE, Record, Shape, header, old_stream, segment,
    segment_with, stream, written,
};

/// A surface with one straight edge and one curved one, whose spline may stand in another body.
/// The spline is the parabola from (0, 0, 0) over (0.1, 0.1, 0) to (0.2, 0, 0).
fn segment_of_parabola(spline: &[F]) -> Vec<Record> {
    let mut shape = Shape {
        points: vec![[0.0; 3], [0.2, 0.0, 0.0]],
        ..Shape::default()
    };
    shape.line(1, 0);
    let mut curve = vec![F::Bool(false), F::Open];
    curve.extend(spline);
    curve.push(F::Close);
    curve.extend(ENDLESS);
    let curve: Record = (&["intcurve", "curve"], curve);
    shape.edges.push((0, 1, false, [0.0, 1.0], curve));
    let plane = [[0.0; 3], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]].map(F::Triple);
    let mut plane = plane.to_vec();
    plane.extend([F::Bool(false), F::Bool(false), F::Bool(false)]);
    let uses = vec![(0, false), (1, false)];
    shape.faces.push(((PLANE, plane), false, vec![uses]));
    shape.records(7)
}

fn parabola() -> Vec<F> {
    let mut fields = vec![F::Name("exactcur"), F::Int(0), F::Int(0), F::Name("nubs")];
    fields.extend([F::Int(2), F::Int(0), F::Int(2)]);
    fields.extend([F::Real(0.0), F::Int(2), F::Real(1.0), F::Int(2)]);
    for point in [[0.0; 3], [0.1, 0.2, 0.0], [0.2, 0.0, 0.0]] {
        fields.extend(point.map(F::Real));
    }
    fields
}

fn volumes(body: &AcisBody) -> (f64, f64) {
    let exact = Solid::from_brep(&body.brep).unwrap();
    exact.check().unwrap();
    // Shown face by face, where nothing turns a face that looks the wrong way.
    let skin = mesh_brep(&body.brep, MeshQuality::Export).unwrap();
    assert!(skin.missing.is_empty(), "{:?}", skin.missing);
    (exact.volume().unwrap(), skin.mesh.enclosed_volume())
}

#[test]
fn a_block_and_drilled_blocks() {
    let bytes = stream(
        5,
        &[
            segment(0, &Shape::block().records(12)),
            segment(1, &Shape::drilled(0.01, false).records(13)),
            segment(2, &Shape::drilled(0.01, true).records(14)),
            segment(3, &Shape::drilled(0.02, false).records(15)),
            segment(4, &Shape::drilled(0.02, true).records(1_848_505_942)),
        ],
    );
    let model = read(&bytes).unwrap();
    assert_eq!((model.scale, model.tolerance), (1000.0, 1e-3));
    assert!(model.notes.is_empty());
    // 200 * 100 * 50, the same less pi * 10^2 * 50, and less pi * 50 / 3 * (10^2 + 10 * 20 + 20^2).
    let block = 1_000_000.0;
    let drilled = block - PI * 5000.0;
    let conical = block - PI * 35_000.0 / 3.0;
    let expected = [
        (12, block),
        (13, drilled),
        (14, drilled),
        (15, conical),
        (1_848_505_942, conical),
    ];
    assert_eq!(model.bodies.len(), expected.len());
    let middle = DVec3::new(100.0, 50.0, 25.0);
    for (body, (id, volume)) in model.bodies.iter().zip(expected) {
        assert!(body.notes.is_empty(), "{:?}", body.notes);
        assert_eq!(body.id, Some(id));
        assert_eq!(body.colour, Some([0.5, 0.25, 1.0]));
        let (exact, shown) = volumes(body);
        assert!((exact / volume - 1.0).abs() < 1e-7, "{id}: {exact}");
        assert!((shown / volume - 1.0).abs() < 1e-3, "{id}: {shown}");
        // The outlines tell the kernel where a face looks, so a wrong `forward` would not show.
        for face in &body.brep.faces {
            let outside = match &face.surface {
                Surface::Plane(frame) => (frame.origin() - middle).dot(frame.z()) > 0.0,
                // Away from the axis is into the material around the hole.
                _ => false,
            };
            assert_eq!(face.forward, outside, "{id}: {:?}", face.surface);
        }
        let size = body.brep.bounds().unwrap().size();
        assert!((size - DVec3::new(200.0, 100.0, 50.0)).length() < 1e-9);
    }
}

/// A turned part may stand on another one with its axis 0.25 millionths of a millimetre beside that
/// one's, and its circles may start in other directions.
#[test]
fn circles_may_start_anywhere_and_lie_a_hair_beside_the_axis() {
    let hair = 2.5e-10;
    let (east, south, west) = (0.0, -PI / 2.0, PI);
    let post = [[0.0, 0.0195, 0.0, east], [0.045, 0.0195, hair, south]];
    let stepped = [
        [0.0, 0.0195, 0.0, east],
        [0.02, 0.0195, hair, south],
        [0.045, 0.011, 0.0, south],
        [0.05, 0.02, hair, west],
    ];
    let cases = [
        // pi * 19.5^2 * 45.
        ("post", &post[..], PI * 17_111.25),
        // pi * (19.5^2 * 20 + 25 / 3 * (19.5^2 + 19.5 * 11 + 11^2) + 5 / 3 * (11^2 + 11 * 20 + 20^2)).
        ("stepped", &stepped[..], PI * 14_804.583_333),
    ];
    for (name, rims, volume) in cases {
        let bytes = stream(1, &[segment(0, &Shape::turned(rims).records(1))]);
        let (exact, shown) = volumes(&read(&bytes).unwrap().bodies[0]);
        assert!((exact / volume - 1.0).abs() < 1e-7, "{name}: {exact}");
        assert!((shown / volume - 1.0).abs() < 1e-2, "{name}: {shown}");
    }
}

/// Its planes are given by points far away. The rounding from there is more than SolidCore's check
/// allows at a corner in the origin of the world.
#[test]
fn a_long_beam_at_the_origin_can_be_cut() {
    let beam = Shape::beam([5.4, 0.1, 0.2], 13.6).records(1);
    let bytes = stream(1, &[segment(0, &beam)]);
    let solid = Solid::from_brep(&read(&bytes).unwrap().bodies[0].brep).unwrap();
    // 5400 * 100 * 200, cut across at 2160.
    for (out, volume) in [(DVec3::X, 43_200_000.0), (-DVec3::X, 64_800_000.0)] {
        let plane = Plane::new(DVec3::X * 2160.0, out).unwrap();
        let part = solid.cut(&[Cut::Trim(plane)]).unwrap();
        part.check().unwrap();
        assert!((part.volume().unwrap() / volume - 1.0).abs() < 1e-7);
    }
}

#[test]
fn every_way_to_write_names_gives_the_same_bodies() {
    let bodies = [
        Shape::block().records(12),
        Shape::drilled(0.02, true).records(13),
    ];
    let with = |numbers| {
        let parts = (0i32..).zip(&bodies);
        let parts: Vec<_> = parts
            .map(|(number, records)| segment_with(numbers, number, records))
            .collect();
        read(&stream(2, &parts)).unwrap()
    };
    // Measured in the test above.
    let expected = with(Numbers::Bytes);
    assert_eq!(expected.bodies.len(), 2);
    assert!(with(Numbers::Digits) == expected, "digits");
    assert!(
        read(&old_stream(&bodies)).unwrap() == expected,
        "no numbers"
    );

    // A single body may follow the key at once.
    let mut alone = header(1);
    alone.extend(KEY);
    alone.extend(written(&mut Names::new(Numbers::Bytes), &bodies[0]));
    alone.extend(END);
    assert!(
        read(&alone).unwrap().bodies == expected.bodies[..1],
        "no segments"
    );

    // A damaged length in this form too: the next body shows where to go on.
    let parts = [0i32, 1, 2].map(|number| {
        let mut part = segment_with(Numbers::Digits, number, &bodies[0]);
        part[6] += u8::from(number == 1);
        part
    });
    let model = read(&stream(3, &parts)).unwrap();
    assert_eq!(whole(&model), (3, 3));
}

#[test]
fn a_transform_places_the_body() {
    let placed = |z: f64| {
        let mut records = Shape::block().records(1);
        // A quarter turn about Z takes X to Y and Y to -X. Then twice the size, then the way.
        let rows = [
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 0.0, z],
            [1.0, 2.0, 3.0],
        ];
        let mut fields = rows.map(F::Triple).to_vec();
        fields.extend([F::Real(2.0), F::Bool(true), F::Bool(false), F::Bool(false)]);
        records[0].1[3] = F::Ref(records.len());
        records.push((&["transform"], fields));
        read(&stream(1, &[segment(0, &records)])).unwrap().bodies
    };
    // The block of 200 x 100 x 50 is 400 along Y and 200 against X, from (1000, 2000, 3000).
    let body = &placed(1.0)[0];
    assert!(body.notes.is_empty(), "{:?}", body.notes);
    let solid = Solid::from_brep(&body.brep).unwrap();
    assert!((solid.volume().unwrap() / 8_000_000.0 - 1.0).abs() < 1e-7);
    let bounds = solid.bounds().unwrap();
    assert!(bounds.min.distance(DVec3::new(800.0, 2000.0, 3000.0)) < 1e-6);
    assert!(bounds.max.distance(DVec3::new(1000.0, 2400.0, 3100.0)) < 1e-6);

    let mirrored = &placed(-1.0)[0];
    assert!(mirrored.brep.faces.is_empty());
    assert_eq!(mirrored.notes.len(), 1);
}

#[test]
fn a_curve_can_stand_in_another_body() {
    let block = segment(0, &Shape::block().records(1));
    let own = segment(1, &segment_of_parabola(&parabola()));
    let borrowed = segment(2, &segment_of_parabola(&[F::Name("ref"), F::Int(0)]));
    let model = read(&stream(3, &[block, own, borrowed.clone()])).unwrap();
    for body in &model.bodies[1..] {
        assert!(body.notes.is_empty(), "{:?}", body.notes);
        assert!(!body.brep.is_closed());
        // Two thirds of the box around the parabola: 200 * 100 * 2 / 3.
        let mesh = mesh_brep(&body.brep, MeshQuality::Export).unwrap().mesh;
        let area: f64 = mesh
            .triangles
            .iter()
            .map(|corners| corners.map(|corner| mesh.positions[corner as usize]))
            .map(|[a, b, c]| (b - a).cross(c - a).length() / 2.0)
            .sum();
        assert!((area / 13_333.333 - 1.0).abs() < 0.01, "{area}");
    }

    // The face is lost, not the rest, where the other body is not there and where the curve could
    // be another one because the damaged body in front of it had one too.
    let own = segment(0, &segment_of_parabola(&parabola()));
    let mut damaged = own.clone();
    damaged[22] = 99;
    for parts in [vec![borrowed.clone()], vec![damaged, own, borrowed]] {
        let model = read(&stream(1, &parts)).unwrap();
        let last = model.bodies.last().unwrap();
        assert!(last.brep.faces.is_empty());
        assert_eq!(last.notes.len(), 1);
    }
}

/// What a damaged stream must still give: whole bodies in the first number, and all in the second.
fn whole(model: &AcisModel) -> (usize, usize) {
    let whole = model.bodies.iter().filter(|body| {
        body.notes.is_empty() && body.brep.is_closed() && body.brep.faces.len() >= 6
    });
    (whole.count(), model.bodies.len())
}

#[test]
fn damage_stays_in_its_body() {
    let part = |number| segment(number, &Shape::drilled(0.01, false).records(number));
    let with = |middle: Vec<u8>, bodies| stream(bodies, &[part(0), middle, part(2)]);
    let edited = |change: &dyn Fn(&mut Vec<Record>)| {
        let mut records = Shape::drilled(0.01, false).records(1);
        change(&mut records);
        with(segment(1, &records), 3)
    };
    let place = |records: &[Record], name: &str| {
        records
            .iter()
            .position(|record| record.0 == [name])
            .unwrap()
    };
    let spoiled = |at: usize, value: u8| {
        let mut middle = part(1);
        middle[at] = value;
        with(middle, 3)
    };
    let good = with(part(1), 3);
    let cases: Vec<(&str, Vec<u8>, (usize, usize))> = vec![
        ("no damage", good.clone(), (3, 3)),
        ("a tag that does not exist", spoiled(22, 99), (2, 3)),
        ("a length that is wrong", spoiled(6, 77), (3, 3)),
        ("a body that is not recognised", spoiled(14, b'x'), (2, 3)),
        ("fewer bodies than announced", with(part(1), 9), (3, 3)),
        (
            "faces in a circle",
            edited(&|records| {
                let face = place(records, "face");
                records[face + 12].1[0] = F::Ref(face);
            }),
            (2, 3),
        ),
        (
            "coedges that never come back",
            edited(&|records| {
                let coedge = place(records, "coedge");
                records[coedge + 3].1[0] = F::Ref(coedge + 1);
            }),
            (2, 3),
        ),
        (
            "a number that names no record",
            edited(&|records| {
                let edge = place(records, "edge");
                records[edge].1[0] = F::Ref(1_000_000_000);
            }),
            (2, 3),
        ),
        (
            "a coordinate that is no number",
            edited(&|records| {
                let point = place(records, "point");
                records[point].1[0] = F::Triple([f64::NAN; 3]);
            }),
            (2, 3),
        ),
        (
            "a spline with two thousand million knots",
            with(
                segment(1, &{
                    let mut spline = parabola();
                    spline[6] = F::Int(i32::MAX);
                    segment_of_parabola(&spline)
                }),
                3,
            ),
            (2, 3),
        ),
        (
            "a shape of another kind",
            edited(&|records| records[6].0 = &["blob", "surface"]),
            (2, 3),
        ),
    ];
    for (name, bytes, expected) in cases {
        let model = read(&bytes).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(whole(&model), expected, "{name}");
        let short = model.notes.len();
        assert_eq!(short, usize::from(name.starts_with("fewer")), "{name}");
        // Whatever is left can be shown without a crash.
        for body in &model.bodies {
            mesh_brep(&body.brep, MeshQuality::Display).unwrap();
        }
    }

    for (bytes, error) in [
        (&b"PK\x03\x04"[..], AcisError::NotAcis),
        (b"3200 0 1 0 \n7 cadwork", AcisError::Unsupported),
        (b"ASM BinaryFile8<", AcisError::Unsupported),
        (&good[..60], AcisError::Header),
    ] {
        assert_eq!(read(bytes).unwrap_err(), error);
    }
}

#[test]
fn any_damage_ends_soon() {
    let drilled = |number| Shape::drilled(0.01, false).records(number);
    let bodies = [drilled(0), drilled(1), segment_of_parabola(&parabola())];
    let segments = |numbers| {
        let parts = (0i32..).zip(&bodies);
        let parts = parts.map(|(number, records)| segment_with(numbers, number, records));
        stream(5, &parts.collect::<Vec<_>>())
    };
    let start = Instant::now();
    let mut random = 1u64;
    for good in [
        segments(Numbers::Bytes),
        segments(Numbers::Digits),
        old_stream(&bodies),
    ] {
        for length in (0..good.len()).step_by(21) {
            if let Ok(model) = read(&good[..length]) {
                assert!(!model.notes.is_empty() || !model.bodies.is_empty());
            }
        }
        for _ in 0..500 {
            let mut bytes = good.clone();
            for _ in 0..5 {
                random = random
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let at = usize::try_from(random >> 33).unwrap() % bytes.len();
                bytes[at] ^= 1 << (random >> 30 & 7);
            }
            if let Ok(model) = read(&bytes) {
                assert!(model.bodies.len() <= bodies.len() + 1);
            }
        }
    }
    // A wire of 20,000 lines, all on one long spline: reading it again for each line would take
    // 27 GB.
    let mut spline = parabola();
    // Two knots at each place, less the degree of 2, plus one.
    let (knots, points) = (20_000, 39_999);
    spline[6] = F::Int(knots);
    spline.truncate(7);
    spline.extend((0..knots).flat_map(|knot| [F::Real(knot.into()), F::Int(2)]));
    spline.extend((0..points * 3).map(|_| F::Real(0.0)));
    let mut records = segment_of_parabola(&spline);
    let edge = records
        .iter()
        .rposition(|record| record.0 == ["edge"])
        .unwrap();
    let shared = records[edge].clone();
    let coedge = records.len();
    for line in 0..20_000usize {
        let place = coedge + 2 * line;
        let links = [F::Ref(place + 2), F::None, F::None, F::Ref(place + 1)];
        records.push((&["coedge"], [&links[..], &[F::Bool(false)]].concat()));
        records.push(shared.clone());
    }
    records[4].1[3] = F::Ref(records.len());
    records.push((&["wire"], vec![F::None, F::Ref(coedge)]));
    let model = read(&stream(1, &[segment(0, &records)])).unwrap();
    assert!(model.bodies[0].brep.edges.len() < 1000);
    assert!(start.elapsed() < Duration::from_secs(60));
}

/// Needs the private samples, see `docs/independence.md`.
#[test]
fn bodies_in_the_samples() {
    let Some(root) = std::env::var_os("FRATOCAD_SAMPLES") else {
        return;
    };
    let folder = std::path::Path::new(&root).join("cadwork");
    let paths = |folder: &std::path::Path| {
        let entries = std::fs::read_dir(folder).unwrap();
        entries.map(|entry| entry.unwrap().path())
    };
    let streams = paths(&folder.join("unpacked"))
        .map(|folder| folder.join("CONTENT_3D.SAB"))
        .chain(paths(&folder).filter(|path| path.extension().is_some_and(|end| end == "sab")));
    let mut found = BTreeMap::new();
    for path in streams {
        let bytes = std::fs::read(path).unwrap();
        let model = read(&bytes).unwrap();
        assert!(model.notes.is_empty());
        let complete = |body: &&AcisBody| body.notes.is_empty() && body.id.is_some();
        assert_eq!(
            model.bodies.iter().filter(complete).count(),
            model.bodies.len()
        );
        let count =
            |wanted: fn(&AcisBody) -> bool| model.bodies.iter().filter(|body| wanted(body)).count();
        let counts = (
            count(|body| body.brep.is_closed()),
            count(|body| !body.brep.faces.is_empty()) - count(|body| body.brep.is_closed()),
            count(|body| body.brep.faces.is_empty() && !body.brep.vertices.is_empty()),
        );
        found.insert(bytes.len(), counts);
    }
    // Solids, surfaces, and lines or points, counted by a separate script: a solid has only faces
    // with one side, a surface only faces with two.
    let expected = [
        (3_142_503, (296, 0, 0)),
        (4_853_801, (82, 76, 72)),
        (4_912_409, (82, 76, 72)),
        (5_117_548, (82, 73, 72)),
        (5_629_620, (762, 0, 103)),
        (8_848_325, (245, 74, 0)),
    ];
    assert_eq!(found, BTreeMap::from(expected));
}
