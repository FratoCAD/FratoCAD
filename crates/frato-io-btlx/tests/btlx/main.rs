//! Tests of the BTLx export. The strongest check is geometric: `reader` turns the file back into
//! cutting shapes from the documented meaning alone, and the solid built from them must equal the
//! solid of the original part in volume, surface and extent, for every joint kind the exporter
//! writes. The import has to bring the same solids back as elements with their cuts.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

#[allow(dead_code)]
#[path = "../../../frato-geom/tests/bodies/mod.rs"]
mod bodies;
mod bore_extent;
mod foreign;
mod reader;
mod timber_joints;

use std::collections::BTreeMap;
use std::f64::consts::PI;

use frato_command::Message;
use frato_geom::{DVec3, Frame, Region, SharedBrep};
use frato_io_btlx::{
    BtlxError, BtlxProject, Equal, NailKind, NailRow, Positions, Unread, export_btlx, finished,
    read_btlx,
};
use frato_kernel::Solid;
use frato_timber::*;

use reader::{El, parse, solids};

fn v(a: [f64; 3]) -> DVec3 {
    DVec3::from(a)
}

fn frame(origin: [f64; 3], x: [f64; 3], y: [f64; 3]) -> Frame {
    Frame::new(v(origin), v(x), v(y)).unwrap()
}

/// A beam with the given section (width along local Y, height along local Z) and length.
fn beam(model: &mut Model, f: Frame, width: f64, height: f64, length: f64) -> ElementId {
    let section = Section::Rect { width, height };
    model
        .add_element(Element::beam(f, section, length).unwrap())
        .unwrap()
}

fn all_ids(model: &Model) -> Vec<ElementId> {
    model.elements().map(|(id, _)| id).collect()
}

fn project() -> BtlxProject {
    BtlxProject {
        document_id: "test".into(),
        name: "Test".into(),
        timestamp: "2026-12-22T10:00:00".into(),
        ..BtlxProject::default()
    }
}

struct Exported {
    xml: String,
    notes: Vec<Message>,
    root: El,
}

/// Which parts the lists take for the same workpiece, as the session asks them.
fn equal_parts(model: &Model, parts: &[Part]) -> BTreeMap<ElementId, Equal> {
    let input = |part: &Part| {
        let attributes = &model.element(part.element).unwrap().attributes;
        let section = match &part.kind {
            Kind::Beam { section, .. } => match *section {
                Section::Rect { width, height } => frato_lists::Section::Rect { width, height },
                Section::Round { diameter } => frato_lists::Section::Round { diameter },
            },
            Kind::Panel { thickness, .. } => frato_lists::Section::Panel {
                thickness: *thickness,
                width: 1.0,
            },
            Kind::Body(_) => frato_lists::Section::Round { diameter: 1.0 },
        };
        frato_lists::PartInput {
            id: part.element.0,
            name: attributes.name.clone(),
            group: String::new(),
            subgroup: String::new(),
            material: attributes.material.clone(),
            comment: String::new(),
            profile: String::new(),
            section,
            length: part.gross_length(),
            blank: part.blank.clone(),
            cuts: part.cuts.iter().map(|c| c.cut.clone()).collect(),
            net_volume: None,
            part_number: None,
        }
    };
    let inputs: Vec<_> = parts.iter().map(input).collect();
    let groups = frato_lists::identical_twins(&inputs, &Default::default()).unwrap();
    let equal = groups.into_iter().flat_map(|twins| {
        let to = ElementId(twins[0].id);
        twins.into_iter().map(move |twin| {
            let (frame, cuts) = (twin.frame, twin.cuts);
            (ElementId(twin.id), Equal { to, frame, cuts })
        })
    });
    equal.collect()
}

fn export(model: &Model) -> Exported {
    export_numbered(model, BTreeMap::new())
}

fn export_numbered(model: &Model, numbers: BTreeMap<ElementId, u32>) -> Exported {
    export_nailed(model, numbers, BTreeMap::new())
}

fn export_nailed(
    model: &Model,
    numbers: BTreeMap<ElementId, u32>,
    nails: BTreeMap<ElementId, Vec<NailRow>>,
) -> Exported {
    // As long as the finished timber, as the session hands them over.
    let parts: Vec<Part> = model
        .parts()
        .into_iter()
        .map(|(_, part)| {
            let part = part.unwrap();
            let cuts: Vec<_> = part.cuts.iter().map(|c| c.cut.clone()).collect();
            let around = Solid::build(&part.blank, &cuts).and_then(|solid| solid.bounds());
            match around {
                Ok(around) => finished(&part, (around.min.x, around.max.x)),
                Err(_) => part,
            }
        })
        .collect();
    let equal = equal_parts(model, &parts);
    let positions = Positions {
        numbers,
        equal,
        nails,
    };
    let (bytes, notes) = export_btlx(&project(), model, &parts, &positions).unwrap();
    let xml = String::from_utf8(bytes).unwrap();
    let root = parse(&xml);
    Exported { xml, notes, root }
}

fn close(a: f64, b: f64, relative: f64, absolute: f64) -> bool {
    (a - b).abs() <= absolute + relative * a.abs().max(b.abs())
}

/// What a part of a model is made of, in the world.
fn solid_of(model: &Model, id: ElementId) -> Solid {
    let part = model.part(id).unwrap();
    assert!(part.issues.is_empty(), "{id}: {:?}", part.issues);
    let cuts: Vec<_> = part.cuts.iter().map(|c| c.cut.clone()).collect();
    let frame = model.element(id).unwrap().frame;
    let solid = Solid::build(&part.blank, &cuts).unwrap();
    solid.placed(&frame).unwrap()
}

/// The import makes the same timbers of the file, with cuts that fit.
fn assert_read_back(model: &Model, exported: &Exported, what: &str) {
    let import = read_btlx(exported.xml.as_bytes()).unwrap();
    let there: Vec<&El> = exported
        .root
        .kid("Project")
        .kid("Parts")
        .all("Part")
        .collect();
    assert_eq!(import.parts.len(), there.len(), "{what}");
    for (part, there) in import.parts.iter().zip(there) {
        // A square cut at the very end takes nothing.
        let unread = Unread {
            idle: 0,
            ..part.unread.clone()
        };
        assert_eq!(unread, Default::default(), "{what}");
        let mut own = there.kid("UserAttributes").kids.iter();
        let ids = own.find(|own| own.a("Name") == "FratoCAD.Elements");
        let ids: Vec<&str> = ids.unwrap().a("Value").split(',').collect();
        assert_eq!(part.frames.len(), ids.len(), "{what}");
        for (frame, id) in part.frames.iter().zip(ids) {
            let what = format!("{what} {id} read back");
            let mut read = Model::new();
            let own = read.add_element(part.element(*frame).unwrap()).unwrap();
            for joint in part.joints(own, frame) {
                read.add_joint(joint).unwrap();
            }
            let id = ElementId(id.trim_start_matches('E').parse().unwrap());
            let (found, expected) = (solid_of(&read, own), solid_of(model, id));
            let (vf, ve) = (found.volume().unwrap(), expected.volume().unwrap());
            assert!(close(vf, ve, 2e-6, 1e-3), "{what}: {vf} against {ve}");
            assert_same_faces(&found, &expected, &what);
        }
    }
}

/// Volume, surface and extent of the file's solid for every element equal those of the model's. Gives
/// the volumes by element.
fn assert_same_solids(model: &Model, exported: &Exported, what: &str) -> BTreeMap<u64, f64> {
    let mut seen = 0;
    let mut volumes = BTreeMap::new();
    for part in exported.root.kid("Project").kid("Parts").all("Part") {
        for (id, solid) in solids(part) {
            let id: u64 = id.trim_start_matches('E').parse().unwrap();
            let element = model.element(ElementId(id)).unwrap();
            if matches!(element.section(), Some(Section::Round { .. })) {
                // Written as the box around it, and said so; see `round_beams_become_boxes`.
                seen += 1;
                continue;
            }
            let original = model.part(ElementId(id)).unwrap();
            let cuts: Vec<_> = original.cuts.iter().map(|c| c.cut.clone()).collect();
            let expected = Solid::build(&original.blank, &cuts)
                .unwrap()
                .placed(&element.frame)
                .unwrap();
            let (vs, ve) = (solid.volume().unwrap(), expected.volume().unwrap());
            assert!(
                close(vs, ve, 2e-6, 1e-3),
                "{what} E{id}: volume {vs} against {ve}"
            );
            let (as_, ae) = (solid.area().unwrap(), expected.area().unwrap());
            assert!(
                close(as_, ae, 2e-5, 1e-2),
                "{what} E{id}: area {as_} against {ae}"
            );
            let (bs, be) = (solid.bounds().unwrap(), expected.bounds().unwrap());
            for (a, b) in [(bs.min, be.min), (bs.max, be.max)] {
                assert!(
                    (a - b).abs().max_element() < 5e-3,
                    "{what} E{id}: extent {bs:?} against {be:?}"
                );
            }
            assert_same_faces(&solid, &expected, &format!("{what} E{id}"));
            volumes.insert(id, vs);
            seen += 1;
        }
    }
    assert_eq!(seen, model.elements().count(), "{what}: parts in the file");
    assert_read_back(model, exported, what);
    volumes
}

/// The flat faces of a solid, those in one plane taken together: normal, middle and area.
fn flat_faces(solid: &Solid) -> Vec<(DVec3, DVec3, f64)> {
    let mut found: Vec<(DVec3, DVec3, f64)> = Vec::new();
    for face in solid.faces().unwrap() {
        let Some(plane) = face.plane else { continue };
        let (normal, middle) = (plane.normal(), plane.origin());
        let same = found
            .iter_mut()
            .find(|(n, m, _)| n.dot(normal) > 1.0 - 1e-9 && normal.dot(*m - middle).abs() < 5e-3);
        match same {
            Some((_, m, area)) => {
                *m = (*m * *area + middle * face.area) / (*area + face.area);
                *area += face.area;
            }
            None => found.push((normal, middle, face.area)),
        }
    }
    found
}

/// Every flat face lies in the same place in both. This is what tells where a cut is: a mortise at
/// the wrong end changes neither volume nor extent.
fn assert_same_faces(found: &Solid, expected: &Solid, what: &str) {
    let (found, expected) = (flat_faces(found), flat_faces(expected));
    assert_eq!(found.len(), expected.len(), "{what}: flat faces");
    for (normal, middle, area) in expected {
        let there = found.iter().any(|(n, m, a)| {
            n.dot(normal) > 1.0 - 1e-9 && m.distance(middle) < 1e-2 && close(*a, area, 1e-4, 1e-2)
        });
        assert!(
            there,
            "{what}: no face at {middle:?}, looking to {normal:?}"
        );
    }
}

fn turn(model: &mut Model) {
    let ids = all_ids(model);
    model
        .rotate_elements(&ids, v([310.0, -120.0, 55.0]), v([1.0, 2.0, 3.0]), 0.7)
        .unwrap();
}

fn mirror(model: &mut Model) {
    let ids = all_ids(model);
    model
        .mirror_elements(&ids, v([100.0, 0.0, 0.0]), v([0.6, 0.0, 0.8]), false)
        .unwrap();
}

/// A timber's solid, and what is said of its joints.
fn built(model: &Model, id: ElementId) -> (Vec<JointIssue>, Solid) {
    let part = model.part(id).unwrap();
    let cuts: Vec<_> = part.cuts.iter().map(|c| c.cut.clone()).collect();
    (part.issues, Solid::build(&part.blank, &cuts).unwrap())
}

/// Every timber has the same solid on the site plan of a survey as at the origin: turned by 37 degrees in plan and 400 m
/// or 1 km away along both axes, where a coordinate is rounded to 1e-10 mm.
fn assert_same_far_out(name: &str, build: impl Fn() -> Model) {
    let near = build();
    for away in [400_000.0, 1_000_000.0] {
        let mut far = near.clone();
        let ids = all_ids(&far);
        far.rotate_elements(&ids, DVec3::ZERO, DVec3::Z, 37.0_f64.to_radians())
            .unwrap();
        far.move_elements(&ids, v([away, away, 0.0])).unwrap();
        for id in ids {
            let ((said, solid), (said_far, solid_far)) = (built(&near, id), built(&far, id));
            let what = format!("{name} {id}, {away} away");
            assert_eq!(said, said_far, "{what}");
            let volumes = (solid.volume().unwrap(), solid_far.volume().unwrap());
            assert!(
                close(volumes.0, volumes.1, 1e-6, 0.0),
                "{what}: {volumes:?}"
            );
            assert_eq!(
                solid.counts().unwrap(),
                solid_far.counts().unwrap(),
                "{what}"
            );
        }
    }
}

/// Checks the scene as drawn, turned about an odd axis and mirrored, and that nothing is said
/// that should not be.
fn check_three_ways(name: &str, build: impl Fn() -> Model, notes: usize, kinds: &[(&str, usize)]) {
    check_ways(
        &["as drawn", "turned", "mirrored"],
        name,
        build,
        notes,
        kinds,
    );
}

fn check_ways(
    ways: &[&str],
    name: &str,
    build: impl Fn() -> Model,
    notes: usize,
    kinds: &[(&str, usize)],
) {
    assert_same_far_out(name, &build);
    for label in ways {
        let mut model = build();
        match *label {
            "turned" => turn(&mut model),
            "mirrored" => mirror(&mut model),
            _ => {}
        }
        let model = &model;
        let exported = export(model);
        let what = format!("{name} {label}");
        assert_eq!(
            exported.notes.len(),
            notes,
            "{what}: {:?}",
            exported.notes.iter().map(|n| &n.en).collect::<Vec<_>>()
        );
        assert_same_solids(model, &exported, &what);
        let wanted: Vec<(String, usize)> =
            kinds.iter().map(|(k, n)| ((*k).to_owned(), *n)).collect();
        assert_eq!(kinds_of(&exported), wanted, "{what}: processings written");
    }
}

/// How many processings of each kind the file holds, counting every transformation.
fn kinds_of(exported: &Exported) -> Vec<(String, usize)> {
    let mut count = BTreeMap::new();
    for part in exported.root.kid("Project").kid("Parts").all("Part") {
        let copies: usize = part.a("Count").parse().unwrap();
        for p in part
            .opt("Processings")
            .map(|p| p.kids.as_slice())
            .unwrap_or_default()
        {
            *count.entry(p.name.clone()).or_insert(0) += copies;
        }
    }
    count.into_iter().collect()
}

// ---- scenes ----

fn end_cuts() -> Model {
    let mut model = Model::new();
    let a = beam(
        &mut model,
        frame([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        80.0,
        160.0,
        2500.0,
    );
    let b = beam(
        &mut model,
        frame([0.0, 500.0, 0.0], [1.0, 1.0, 0.5], [0.0, 0.0, 1.0]),
        80.0,
        160.0,
        2500.0,
    );
    let c = beam(
        &mut model,
        frame([0.0, 1500.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        100.0,
        100.0,
        2500.0,
    );
    for (element, end, mitre, plumb, inset) in [
        (a, End::Start, 0.5, 0.2, 0.0),
        (a, End::End, -0.3, 0.0, 0.0),
        (b, End::End, 0.4, -0.35, 5.0),
        (b, End::Start, 0.0, 0.5, 0.0),
        (c, End::Start, 0.0, 0.6, 0.0),
        (c, End::End, 0.9, 0.0, 0.0),
    ] {
        model
            .add_joint(JointParams::EndCut(EndCut {
                element,
                end,
                mitre,
                plumb,
                inset,
            }))
            .unwrap();
    }
    model
}

fn ridge_trim_plane() -> Model {
    let mut model = Model::new();
    let pitch = PI / 6.0;
    let (s, c) = pitch.sin_cos();
    let apex = DVec3::new(0.0, 0.0, 3000.0 * pitch.tan());
    let (length, h) = (3600.0, 180.0);
    // Two rafters whose upper edges meet at the apex; the second is the mirror image of the first.
    let o1 = apex - length * DVec3::new(c, 0.0, s) - h * DVec3::new(-s, 0.0, c) - 40.0 * DVec3::Y;
    let o2 = apex - length * DVec3::new(-c, 0.0, s) - h * DVec3::new(s, 0.0, c) + 40.0 * DVec3::Y;
    let first = beam(
        &mut model,
        frame(o1.to_array(), [c, 0.0, s], [0.0, 1.0, 0.0]),
        80.0,
        h,
        length,
    );
    let second = beam(
        &mut model,
        frame(o2.to_array(), [-c, 0.0, s], [0.0, -1.0, 0.0]),
        80.0,
        h,
        length,
    );
    model
        .add_joint(JointParams::RidgeCut(RidgeCut::Pair {
            first,
            first_end: End::End,
            second,
            second_end: End::End,
            gap: 0.0,
        }))
        .unwrap();
    model
        .add_joint(JointParams::RidgeCut(RidgeCut::Plumb {
            element: first,
            end: End::Start,
        }))
        .unwrap();
    // A plane through the middle of the second rafter, and a guest trimmed to a host's face.
    model
        .add_joint(JointParams::PlaneCut(PlaneCut {
            element: second,
            point: v([2500.0, 40.0, 90.0]),
            normal: v([1.0, 0.4, -0.3]),
            keep: v([0.0, 40.0, 90.0]),
        }))
        .unwrap();
    let host = beam(
        &mut model,
        frame([4000.0, -50.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        100.0,
        100.0,
        1500.0,
    );
    let guest = beam(
        &mut model,
        frame([4300.0, 450.0, 10.0], [0.0, -1.0, 0.05], [1.0, 0.0, 0.0]),
        60.0,
        80.0,
        400.0,
    );
    model
        .add_joint(JointParams::Trim(Trim {
            guest,
            guest_end: End::End,
            host,
            host_face: Face::YMax,
        }))
        .unwrap();
    model
}

fn drillings() -> Model {
    let mut model = Model::new();
    let host = beam(
        &mut model,
        frame([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        100.0,
        200.0,
        2000.0,
    );
    for (origin, direction, diameter, depth) in [
        ([500.0, 50.0, 200.0], [0.0, 0.0, -1.0], 20.0, Some(60.0)),
        ([800.0, 0.0, 100.0], [0.0, 1.0, 0.0], 30.0, None),
        ([0.0, 50.0, 100.0], [1.0, 0.0, 0.0], 16.0, Some(120.0)),
        (
            [1200.0, 50.0, 200.0],
            [0.5, 0.0, -0.866_025_403_784],
            18.0,
            None,
        ),
        ([1500.0, 50.0, 0.0], [0.0, 0.0, 1.0], 12.0, Some(80.0)),
        ([300.0, 100.0, 60.0], [0.0, -1.0, 0.0], 14.0, None),
        ([1800.0, 30.0, 200.0], [-0.3, 0.2, -1.0], 10.0, None),
        ([2000.0, 50.0, 120.0], [-1.0, 0.0, 0.0], 25.0, None),
        // Blind and aslant, and from the middle of the wood out of the top.
        ([1000.0, 0.0, 60.0], [0.4, 1.0, 0.3], 22.0, Some(70.0)),
        ([700.0, 60.0, 90.0], [0.2, -0.1, 1.0], 15.0, Some(400.0)),
    ] {
        model
            .add_joint(JointParams::Drilling(Drilling {
                elements: vec![host],
                origin: v(origin),
                direction: v(direction),
                diameter,
                depth,
                anchor: None,
            }))
            .unwrap();
    }
    model
}

/// A host along X with its middle at x = 1000, section 120 x 160, and a guest that meets one of
/// its faces square, rolled about its own axis by `roll`.
fn tenon_scene(face: Face, end: End, roll: f64, length: f64) -> Model {
    let mut model = Model::new();
    let host = beam(
        &mut model,
        frame([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        120.0,
        160.0,
        2000.0,
    );
    let (touch, inward, up) = match face {
        Face::YMin => ([1000.0, 0.0, 80.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        Face::YMax => ([1000.0, 120.0, 80.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
        Face::ZMin => ([1000.0, 60.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        _ => ([1000.0, 60.0, 160.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
    };
    let (width, height, run) = (80.0, 100.0, 600.0);
    let x = if end == End::End {
        v(inward)
    } else {
        -v(inward)
    };
    let turned = Frame::new(DVec3::ZERO, x, v(up))
        .unwrap()
        .rotated(DVec3::ZERO, x, roll)
        .unwrap();
    let (y, z) = (turned.y(), turned.z());
    let mut origin = v(touch) - y * (width / 2.0) - z * (height / 2.0);
    if end == End::End {
        origin -= x * run;
    }
    let guest = beam(
        &mut model,
        Frame::new(origin, x, y).unwrap(),
        width,
        height,
        run,
    );
    model
        .add_joint(JointParams::Tenon(Tenon {
            guest,
            guest_end: end,
            host,
            host_face: face,
            thickness: 30.0,
            width: 60.0,
            length,
            offset_y: 5.0,
            offset_z: -10.0,
            play: 1.5,
            direction: TenonDirection::Axis,
            shape: TenonShape::Square,
        }))
        .unwrap();
    model
}

/// Two 100 x 100 beams crossing in one level at `degrees`, lapped.
fn lap_scene(degrees: f64, ratio: f64, clearance: f64, back_cut: Option<f64>) -> Model {
    let mut model = Model::new();
    let first = beam(
        &mut model,
        frame([0.0, -50.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        100.0,
        100.0,
        1500.0,
    );
    let d = DVec3::new(degrees.to_radians().cos(), degrees.to_radians().sin(), 0.0);
    let f = Frame::new(DVec3::ZERO, d, DVec3::Z).unwrap();
    let origin = v([750.0, 0.0, 50.0]) - d * 500.0 - f.y() * 50.0 - f.z() * 50.0;
    let second = beam(
        &mut model,
        Frame::new(origin, d, DVec3::Z).unwrap(),
        100.0,
        100.0,
        if back_cut.is_some() { 520.0 } else { 1000.0 },
    );
    model
        .add_joint(JointParams::HalfLap(HalfLap {
            first,
            second,
            ratio,
            clearance,
            opposite: false,
            side_clearance: None,
            back_cut,
        }))
        .unwrap();
    model
}

fn splice_scene(open: Face) -> Model {
    let mut model = Model::new();
    let first = beam(
        &mut model,
        frame([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        80.0,
        160.0,
        1500.0,
    );
    let second = beam(
        &mut model,
        frame([1520.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        80.0,
        160.0,
        1500.0,
    );
    model
        .add_joint(JointParams::Splice(Splice {
            first,
            first_end: End::End,
            second,
            second_end: End::Start,
            open,
            kind: SpliceKind::HalfLap,
            length: 300.0,
            clearance: 1.0,
            step: None,
            face_clearance: 0.0,
            wedge: 0.0,
        }))
        .unwrap();
    model
}

fn notch_scene(round: bool, run: f64) -> Model {
    let mut model = Model::new();
    let host = beam(
        &mut model,
        frame([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        100.0,
        200.0,
        2000.0,
    );
    // A guest along Y through the host's middle, level with its top.
    let f = frame([1000.0, -400.0, 140.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let guest = if round {
        model
            .add_element(Element::beam(f, Section::Round { diameter: 60.0 }, run).unwrap())
            .unwrap()
    } else {
        beam(&mut model, f, 60.0, 60.0, run)
    };
    model
        .add_joint(JointParams::Notch(Notch {
            hosts: vec![host],
            guests: vec![guest],
            clearance: 2.0,
        }))
        .unwrap();
    model
}

fn panel_scene() -> Model {
    let mut model = Model::new();
    let outline = Region::new(
        [
            [0.0, 0.0],
            [1000.0, 0.0],
            [1000.0, 400.0],
            [500.0, 400.0],
            [500.0, 800.0],
            [0.0, 800.0],
        ]
        .iter()
        .map(|p| frato_geom::DVec2::new(p[0], p[1]))
        .collect(),
        vec![
            [
                [100.0, 100.0],
                [200.0, 100.0],
                [200.0, 200.0],
                [100.0, 200.0],
            ]
            .iter()
            .map(|p| frato_geom::DVec2::new(p[0], p[1]))
            .collect(),
        ],
    )
    .unwrap();
    let panel = model
        .add_element(
            Element::panel(
                frame([100.0, 200.0, 300.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                outline,
                22.0,
            )
            .unwrap(),
        )
        .unwrap();
    for (origin, depth) in [
        ([800.0, 400.0, 322.0], None),
        ([400.0, 800.0, 322.0], Some(10.0)),
    ] {
        model
            .add_joint(JointParams::Drilling(Drilling {
                elements: vec![panel],
                origin: v(origin),
                direction: v([0.0, 0.0, -1.0]),
                diameter: 40.0,
                depth,
                anchor: None,
            }))
            .unwrap();
    }
    model
}

// ---- tests ----

/// By the drawing of the reference sides in the manual (page 5): seen from the start face along the
/// part, Y runs up over the height and Z to the right over the width. Side 1 is below, 2 on the left,
/// 3 above, 4 on the right. Seen from outside with X to the right, each of them has its zero at the
/// start and its Y running up: on side 1 from left to right, on 2 downwards, on 3 from right to left,
/// on 4 upwards. The start face (5) has its zero below on the left, with X to the right and Y up; the
/// end face (6) above on the left, with X to the right and Y down.
///
/// The holes are given in the world. The purlin runs along the world's X, so its left is at y = 140
/// and its right at y = 0. It is the same wood whether it was drawn upright, lying and then turned up,
/// or upside down. The sole plate has its height of 160 along the world's Y, so what is above in the
/// building is its side 4. The square post has no upper side: its height runs along the local Z, here
/// the world's Y, and its right is at x = 0.
#[test]
fn how_timbers_lie_in_the_file() {
    // Where a hole starts and its way, then the side with `StartX` and `StartY`.
    type Hole = ([f64; 3], [f64; 3], (&'static str, f64, f64));
    // The timber with its `Width` and `Height`.
    type Row<'a> = (&'a str, Element, (&'a str, &'a str), &'a [Hole]);
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let less = |v: [f64; 3]| v.map(|n: f64| -n);
    let bar = |frame, width, height, length| {
        let section = Section::Rect { width, height };
        Element::beam(frame, section, length).unwrap()
    };
    let round = Section::Round { diameter: 120.0 };
    let corners = [[0.0, 0.0], [1000.0, 0.0], [1000.0, 600.0], [0.0, 600.0]];
    let corners = corners.map(frato_geom::DVec2::from).to_vec();
    let sheet = Region::new(corners, Vec::new()).unwrap();
    let purlin: &[Hole] = &[
        ([500.0, 40.0, 0.0], z, ("1", 500.0, 100.0)),
        ([900.0, 140.0, 90.0], less(y), ("2", 900.0, 190.0)),
        ([500.0, 40.0, 280.0], less(z), ("3", 500.0, 40.0)),
        ([700.0, 0.0, 90.0], y, ("4", 700.0, 90.0)),
        ([0.0, 30.0, 200.0], x, ("5", 110.0, 200.0)),
        ([3000.0, 30.0, 200.0], less(x), ("6", 110.0, 80.0)),
    ];
    let lying = frame([0.0, 140.0, 0.0], x, z);
    let upside_down = frame([0.0, 140.0, 280.0], x, less(y));
    let upright = frame([0.0; 3], z, x);
    let rows: [Row; 7] = [
        (
            "purlin",
            bar(Frame::WORLD, 140.0, 280.0, 3000.0),
            ("140", "280"),
            purlin,
        ),
        (
            "purlin, drawn lying",
            bar(lying, 280.0, 140.0, 3000.0),
            ("140", "280"),
            purlin,
        ),
        (
            "purlin, upside down",
            bar(upside_down, 140.0, 280.0, 3000.0),
            ("140", "280"),
            purlin,
        ),
        (
            "sole plate",
            bar(Frame::WORLD, 160.0, 80.0, 3000.0),
            ("80", "160"),
            &[
                ([500.0, 40.0, 80.0], less(z), ("4", 500.0, 40.0)),
                ([0.0, 30.0, 50.0], x, ("5", 50.0, 30.0)),
            ],
        ),
        (
            "square post",
            bar(upright, 100.0, 100.0, 2400.0),
            ("100", "100"),
            &[([30.0, 100.0, 500.0], less(y), ("3", 500.0, 30.0))],
        ),
        (
            "round timber",
            Element::beam(Frame::WORLD, round, 3000.0).unwrap(),
            ("120", "120"),
            &[([500.0, 60.0, 120.0], less(z), ("3", 500.0, 60.0))],
        ),
        (
            "sheet",
            Element::panel(Frame::WORLD, sheet, 20.0).unwrap(),
            ("600", "20"),
            &[([500.0, 40.0, 20.0], less(z), ("3", 500.0, 40.0))],
        ),
    ];
    for (name, element, size, holes) in rows {
        let mut model = Model::new();
        let id = model.add_element(element).unwrap();
        for (origin, direction, _) in holes {
            let hole = Drilling {
                elements: vec![id],
                origin: v(*origin),
                direction: v(*direction),
                diameter: 10.0,
                depth: Some(15.0),
                anchor: None,
            };
            model.add_joint(JointParams::Drilling(hole)).unwrap();
        }
        let exported = export(&model);
        let part = exported.root.kid("Project").kid("Parts").kid("Part");
        assert_eq!((part.a("Width"), part.a("Height")), size, "{name}");
        let written = part.kid("Processings").all("Drilling");
        let written = written.map(|d| (d.a("ReferencePlaneID"), d.f("StartX"), d.f("StartY")));
        let by_hand = holes.iter().map(|(.., place)| *place);
        assert!(written.eq(by_hand), "{name}: {}", exported.xml);
    }
}

/// Hand derivation. The beam is 100 wide, 200 high and 1000 long. The end cut turns the end plane by
/// 45 degrees about Z, so its normal is (cos 45, sin 45, 0) and it passes through the corner
/// (1000, 0): at y = 0 the end stays at x = 1000, at y = 100 it is at x = 900. Reference side 1, the
/// underside, has its edge at y = 100 and its Y axis along -Y, so the plane meets the reference edge
/// at x = 900; there the angle between the edge (looking back towards the start) and the cut line,
/// which leaves towards (+1, -1), is 135 degrees, and the cut stands square to the side. Side 1 is
/// chosen because it makes the inclination 90 degrees.
#[test]
fn end_cut_parameters_by_hand() {
    let mut model = Model::new();
    let id = beam(&mut model, Frame::WORLD, 100.0, 200.0, 1000.0);
    model
        .add_joint(JointParams::EndCut(EndCut {
            element: id,
            end: End::End,
            mitre: PI / 4.0,
            plumb: 0.0,
            inset: 0.0,
        }))
        .unwrap();
    let exported = export(&model);
    let part = exported.root.kid("Project").kid("Parts").kid("Part");
    assert_eq!(
        (part.a("Length"), part.a("Width"), part.a("Height")),
        ("1000", "100", "200")
    );
    let cut = part.kid("Processings").kid("JackRafterCut");
    assert_eq!(cut.a("ReferencePlaneID"), "1");
    assert_eq!(cut.t("Orientation"), "end");
    assert_eq!(
        (cut.f("StartX"), cut.f("Angle"), cut.f("Inclination")),
        (900.0, 135.0, 90.0)
    );
    assert!(exported.notes.is_empty());
}

/// Hand derivation for a tenon. The guest is 80 x 100 (width along local Y, height along local
/// Z) and 600 long, its end touches the host; the tenon is 30 thick (along Y) and 60 wide (along
/// Z), 70 long, moved by +5 in Y and -10 in Z. The shoulder is at x = 600, the tenon's middle at
/// y = 40 + 5 = 45, z = 50 - 10 = 40. The long side of the tenon (60) must run along the depth,
/// which is true for side 1 (depth along +Z): the tenon's top lies at z = 40 - 30 = 10, and the
/// middle is 80 - 45 = 35 from the reference edge of side 1 at y = 80.
#[test]
fn tenon_parameters_by_hand() {
    let model = tenon_scene(Face::YMin, End::End, 0.0, 70.0);
    let exported = export(&model);
    assert!(exported.notes.is_empty(), "{:?}", exported.notes);
    let parts: Vec<&El> = exported
        .root
        .kid("Project")
        .kid("Parts")
        .all("Part")
        .collect();
    let guest = parts.iter().find(|p| p.a("Length") == "670").unwrap();
    let tenon = guest.kid("Processings").kid("Tenon");
    assert_eq!(tenon.a("ReferencePlaneID"), "1");
    assert_eq!(tenon.t("Orientation"), "end");
    let values: Vec<f64> = [
        "StartX",
        "StartY",
        "StartDepth",
        "Length",
        "Width",
        "Height",
    ]
    .iter()
    .map(|n| tenon.f(n))
    .collect();
    assert_eq!(values, [600.0, 35.0, 10.0, 60.0, 30.0, 70.0]);
}

#[test]
fn cuts_and_drillings_rebuild_the_solids() {
    check_three_ways("end cuts", end_cuts, 0, &[("JackRafterCut", 6)]);
    // The plane through the middle of the second rafter takes its ridge cut away with the wood.
    check_three_ways(
        "ridge, plane and trim",
        ridge_trim_plane,
        0,
        &[("JackRafterCut", 4)],
    );
    check_three_ways("drillings", drillings, 0, &[("Drilling", 10)]);
    // The upper beam gets the slotted hole with its countersink, the lower one a round hole.
    check_three_ways(
        "slotted hole",
        slotted_hole,
        0,
        &[("Drilling", 1), ("Mortise", 2)],
    );
}

/// Four bores of 14 at 40 degrees in a row 150 apart go through a beam 240 high, each 240 / cos 40 long, and a joist hangs on
/// another in a hanger let into it by its sheet, with a bracket beside it.
#[test]
fn steel_and_a_row_of_bores_far_out() {
    let bores = || {
        let mut model = Model::new();
        let lies = frame([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        beam(&mut model, lies, 160.0, 240.0, 3000.0);
        let slant = 40.0_f64.to_radians();
        let at = Placement {
            start: v([500.0, 80.0, 240.0]),
            direction: v([slant.sin(), 0.0, -slant.cos()]),
            reach: None,
            along: Some(DVec3::X),
            across: None,
            count: 4,
            spacing: Some(150.0),
            rows: 1,
            row_spacing: None,
            slot: None,
        };
        let parts = FastenerParts::new(FastenerKind::Bore, 14.0);
        let row = fastener::place(&model, &parts, &at, None).unwrap();
        model
            .add_joint(JointParams::Fastener(Box::new(row)))
            .unwrap();
        model
    };
    let by_hand = 4.0 * PI / 4.0 * 14.0 * 14.0 * 240.0 / 40.0_f64.to_radians().cos();
    let model = bores();
    let id = all_ids(&model)[0];
    let taken = 3000.0 * 160.0 * 240.0 - built(&model, id).1.volume().unwrap();
    assert!(close(taken, by_hand, 1e-6, 0.0), "{taken}, {by_hand}");
    assert_same_far_out("row of bores", bores);

    assert_same_far_out("hanger and bracket", || {
        let mut model = Model::new();
        let lies = frame([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let host = beam(&mut model, lies, 120.0, 240.0, 3000.0);
        let hangs = frame([1000.0, 120.0, 40.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]);
        let guest = beam(&mut model, hangs, 80.0, 200.0, 2000.0);
        let hanger = Hanger {
            guest,
            guest_end: End::Start,
            host,
            host_face: Face::YMax,
            seat: Face::ZMin,
            is_inside: false,
            let_in: true,
            width: None,
            height: None,
            depth: None,
            flange: None,
            sheet: None,
            nails_host: None,
            nails_guest: None,
        };
        let bracket = Bracket {
            guest,
            guest_face: Face::YMin,
            host,
            host_face: Face::YMax,
            leg_guest: 90.0,
            leg_host: 90.0,
            width: 60.0,
            sheet: 2.5,
            count: 1,
            spacing: None,
            offset: 0.0,
            both: false,
            nails: None,
        };
        model.add_joint(JointParams::Hanger(hanger)).unwrap();
        model.add_joint(JointParams::Bracket(bracket)).unwrap();
        let whole = 80.0 * 200.0 * 2000.0;
        assert!(built(&model, guest).1.volume().unwrap() < whole - 1.0);
        model
    });
}

/// A hole 70 wide goes down 180 at 0.6 of its length, so its axis is out after 300. Its slanting bottom is out only where its
/// last rim is, 35 x 0.8 / 0.6 = 46.67 later. Until then it has a depth: 0.6 of its length, below the timber too.
///
/// It may also leave over a corner, past no side as a whole. Down at 45 degrees from x = 640, z = 180 it ends at 830, -10.
/// Its bottom lies where x - z = 840, and the wood ends at 820 - 0; after 170 it lies at 800 and stands in the corner.
///
/// Through 50 m of wood from z = 179.99 it falls by 180 and ends 0.05 behind the end face at z = -0.01, its bottom tilted by
/// 180 in 50000: at z = 0 that is still behind the end face, and further up more so. A depth of 50000.05 would be more than
/// BTLx allows.
#[test]
fn a_hole_goes_through_only_with_its_whole_bottom() {
    let (slanting, corner) = ([0.8, 0.0, -0.6], [1.0, 0.0, -1.0]);
    let (top, edge) = ([310.0, 60.0, 180.0], [640.0, 8.0, 180.0]);
    let root = 2.0_f64.sqrt();
    let grazing = 50_000.05 * 1.0_f64.hypot(180.0 / 50_000.0);
    for (length, from, direction, long, depth) in [
        (820.0, top, slanting, 290.0, Some(174.0)),
        (820.0, top, slanting, 300.0, Some(180.0)),
        (820.0, top, slanting, 346.0, Some(207.6)),
        (820.0, top, slanting, 347.0, None),
        (820.0, top, [0.0, 0.0, -1.0], 180.0, None),
        (820.0, edge, corner, 170.0 * root, Some(170.0)),
        (820.0, edge, corner, 190.0 * root, None),
        (
            50_000.0,
            [0.0, 60.0, 179.99],
            [50_000.0, 0.0, -180.0],
            grazing,
            None,
        ),
    ] {
        let model = bored(length, from, direction, long);
        let exported = export(&model);
        assert!(exported.notes.is_empty(), "{:?}", exported.notes);
        let part = exported.root.kid("Project").kid("Parts").kid("Part");
        let written = part.kid("Processings").kid("Drilling");
        let found = written.yes("DepthLimited").then(|| written.f("Depth"));
        let is_right = match (found, depth) {
            (Some(found), Some(depth)) => close(found, depth, 0.0, 1e-5),
            (found, depth) => found == depth,
        };
        assert!(is_right, "{long}: {found:?} written, by hand {depth:?}");
        // The kernel does not close a body of 50 m with a hole that grazes its top; there the words of the file have to do.
        if length < 1_000.0 {
            assert_same_solids(&model, &exported, &format!("{long} long"));
        }
    }

    // Down the length of a bar and still in the wood after 50.01 m, deeper than BTLx has it.
    let model = bored(60_000.0, [0.0, 60.0, 90.0], [1.0, 0.0, 0.0], 50_010.0);
    let exported = export(&model);
    assert_eq!(kinds_of(&exported), []);
    let notes: Vec<&str> = exported.notes.iter().map(|note| note.en.as_str()).collect();
    let is_told = matches!(notes[..], [note] if note.starts_with("Drilling, 1 time, part #1: ")
        && note.contains("outside what BTLx allows"));
    assert!(is_told, "{notes:?}");
}

/// A timber 120 wide and 180 high with a hole of 70.
fn bored(length: f64, from: [f64; 3], direction: [f64; 3], long: f64) -> Model {
    let mut model = Model::new();
    let place = frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let hole = Drilling {
        elements: vec![beam(&mut model, place, 120.0, 180.0, length)],
        origin: v(from),
        direction: v(direction),
        diameter: 70.0,
        depth: Some(long),
        anchor: None,
    };
    model.add_joint(JointParams::Drilling(hole)).unwrap();
    model
}

/// A hole 18 wide, 60 long and askew, through two beams. It and its countersink have round ends in eight strokes for a
/// quarter, as the reader draws them.
fn slotted_hole() -> Model {
    let mut model = Model::new();
    for z in [100.0, 0.0] {
        let lies = frame([0.0, 0.0, z], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        beam(&mut model, lies, 100.0, 100.0, 1000.0);
    }
    let mut parts = FastenerParts::new(FastenerKind::Bore, 18.0);
    parts.head = Sink {
        depth: 10.0,
        diameter: Some(20.0),
    };
    parts.slot = Some(Slot {
        length: 60.0,
        timbers: SlotIn::Head,
    });
    let at = Placement {
        start: v([500.0, 50.0, 200.0]),
        direction: DVec3::NEG_Z,
        reach: None,
        along: None,
        across: None,
        count: 1,
        spacing: None,
        rows: 1,
        row_spacing: None,
        slot: Some(v([2.0, 1.0, 0.0])),
    };
    let bolt = fastener::place(&model, &parts, &at, None).unwrap();
    model
        .add_joint(JointParams::Fastener(Box::new(bolt)))
        .unwrap();
    model
}

// The processings are four tests so that they run side by side: each builds and compares dozens
// of solids with the real kernel.
#[test]
fn tenons_rebuild_the_solids() {
    const TENON: &[(&str, usize)] = &[("Mortise", 1), ("Tenon", 1)];
    for (face, end) in [
        (Face::YMin, End::End),
        (Face::YMax, End::Start),
        (Face::ZMin, End::End),
        (Face::ZMax, End::Start),
    ] {
        let name = format!("tenon {face:?} {end:?}");
        check_three_ways(&name, || tenon_scene(face, end, 0.0, 70.0), 0, TENON);
    }
    check_three_ways(
        "tenon rolled",
        || tenon_scene(Face::YMin, End::End, 0.52, 70.0),
        0,
        TENON,
    );
    check_three_ways(
        "tenon rolled square",
        || tenon_scene(Face::ZMax, End::Start, FRAC_PI_2, 70.0),
        0,
        TENON,
    );
    check_three_ways(
        "tenon through",
        || tenon_scene(Face::YMin, End::End, 0.0, 150.0),
        0,
        TENON,
    );
}

#[test]
fn laps_and_splices_rebuild_the_solids() {
    for (degrees, ratio, clearance) in [
        (90.0, 0.5, 0.0),
        (60.0, 0.5, 0.0),
        (90.0, 0.3, 2.0),
        (120.0, 0.7, 1.0),
    ] {
        let name = format!("lap {degrees} {ratio} {clearance}");
        check_three_ways(
            &name,
            || lap_scene(degrees, ratio, clearance, None),
            0,
            &[("Lap", 2)],
        );
    }
    // The second ends at the first: square to it 20 before the far side, or slanting along it.
    check_three_ways(
        "lap cut back",
        || lap_scene(90.0, 0.5, 2.0, Some(20.0)),
        0,
        &[("Lap", 2)],
    );
    check_three_ways(
        "slanting lap, flush",
        || lap_scene(60.0, 0.5, 0.0, Some(0.0)),
        0,
        &[("JackRafterCut", 1), ("Lap", 2)],
    );
    for open in [Face::ZMax, Face::ZMin, Face::YMax, Face::YMin] {
        let name = format!("splice {open:?}");
        check_three_ways(&name, || splice_scene(open), 0, &[("Lap", 2)]);
    }
}

/// A timber 100 wide and 200 high that is drawn from 0 to `length`, with the planes at which it ends and what lies between.
fn drawn_longer(length: f64, ends: &[(f64, [f64; 3])], bores: &[f64], has_seat: bool) -> Model {
    let mut model = Model::new();
    let element = beam(&mut model, Frame::WORLD, 100.0, 200.0, length);
    for (x, normal) in ends {
        let cut = PlaneCut {
            element,
            point: v([*x, 0.0, 0.0]),
            normal: v(*normal),
            keep: v([1500.0, 50.0, 100.0]),
        };
        model.add_joint(JointParams::PlaneCut(cut)).unwrap();
    }
    for x in bores {
        let bore = Drilling {
            elements: vec![element],
            origin: v([*x, 50.0, 200.0]),
            direction: DVec3::NEG_Z,
            diameter: 20.0,
            depth: None,
            anchor: None,
        };
        model.add_joint(JointParams::Drilling(bore)).unwrap();
    }
    if has_seat {
        let faces = [1.0, -1.0].map(|way| {
            let away = v([way, 0.0, -1.0]);
            RecessSide {
                point: v([1500.0, 50.0, 40.0]),
                away,
            }
        });
        let seat = Recess {
            element,
            sides: faces.to_vec(),
            counted: None,
        };
        model.add_joint(JointParams::Recess(seat)).unwrap();
    }
    model
}

/// A post drawn up to 100 into the rail that it carries, with a tenon 30 x 60 x 70.
fn tenon_drawn_into_its_host() -> Model {
    let mut model = tenon_scene(Face::YMin, End::End, 0.0, 70.0);
    let guest = all_ids(&model)[1];
    let mut element = model.element(guest).unwrap().clone();
    let Kind::Beam { length, .. } = &mut element.kind else {
        panic!("a beam");
    };
    *length += 100.0;
    model.replace_element(guest, element).unwrap();
    model
}

/// The blank in the file begins and ends where the finished timber does, by its longest point, and everything counts from there.
///
/// The slanting ends go 1 along for 2 up. From 300 at the bottom to 400 at the top and from 2300 to 2400 the timber is
/// everywhere 2000 long, from its first to its last point 2100: 100 x 200 x 2000 = 40e6.
/// Between square ends it has a hole of 20, pi x 100 x 200 = 62 831.853, and a seat of two faces at 45 degrees that meet 40 up:
/// 40 x 40 x 100 = 160 000. What lies in the wood that is cut off is not in the file, and neither is a cut further out.
/// A hole at 2705 is 5 beyond the end at 2700; its rim takes 100 acos 0.5 - 5 sqrt 75 = 61.4185 of the end, 200 high.
/// The tenon of 70 stands at 600 as before: 80 x 100 x 600 + 30 x 60 x 70 = 4 926 000.
#[test]
fn the_blank_is_as_long_as_the_finished_timber() {
    const START: (f64, [f64; 3]) = (200.0, [1.0, 0.0, 0.0]);
    const END: (f64, [f64; 3]) = (2700.0, [1.0, 0.0, 0.0]);
    let slanting = [(300.0, [1.0, 0.0, -0.5]), (2300.0, [1.0, 0.0, -0.5])];
    let hole = 20_000.0 * PI;
    let seat = 160_000.0;
    let bores = [100.0, 1000.0, 2900.0];
    let far = (2800.0, [1.0, 0.0, 0.2]);
    type Case<'a> = (&'a str, Model, [f64; 3], &'a [(&'a str, &'a [f64])]);
    let cases: [Case; 8] = [
        (
            "plumb at both ends",
            drawn_longer(3000.0, &slanting, &[], false),
            [2100.0, 300.0, 40e6],
            // The planes are upright to the sides 2 and 4. The edge of side 2 is the upper one: from 400 to 2400, the blank from 300.
            &[("JackRafterCut", &[100.0, 2100.0])],
        ),
        (
            "too long at the start",
            drawn_longer(3000.0, &[START], &bores, true),
            [2800.0, 200.0, 56e6 - 2.0 * hole - seat],
            &[
                ("JackRafterCut", &[0.0]),
                ("Drilling", &[800.0, 2700.0]),
                ("BirdsMouth", &[1300.0]),
            ],
        ),
        (
            "too long at the end",
            drawn_longer(3000.0, &[END, far], &bores, true),
            [2700.0, 0.0, 54e6 - 2.0 * hole - seat],
            &[
                ("JackRafterCut", &[2700.0]),
                ("Drilling", &[100.0, 1000.0]),
                ("BirdsMouth", &[1500.0]),
            ],
        ),
        (
            "too long at both",
            drawn_longer(3000.0, &[far, START, END], &bores, true),
            [2500.0, 200.0, 50e6 - hole - seat],
            &[
                ("JackRafterCut", &[0.0, 2500.0]),
                ("Drilling", &[800.0]),
                ("BirdsMouth", &[1300.0]),
            ],
        ),
        (
            "as drawn",
            drawn_longer(3000.0, &[], &[1000.0], false),
            [3000.0, 0.0, 60e6 - hole],
            &[("Drilling", &[1000.0])],
        ),
        (
            // As after a change of a roof: the cut at the end takes all but nothing, and is read as one that takes nothing.
            "all but as long as drawn",
            drawn_longer(3000.0, &[(2999.99996, [1.0, 0.0, 0.0])], &[], false),
            [3000.0, 0.0, 60e6],
            &[("JackRafterCut", &[2999.99996])],
        ),
        (
            "the rim of a hole in the end",
            drawn_longer(3000.0, &[END], &[2705.0], false),
            [2700.0, 0.0, 54e6 - 200.0 * 61.4185],
            &[("JackRafterCut", &[2700.0]), ("Drilling", &[2705.0])],
        ),
        (
            "a tenon",
            tenon_drawn_into_its_host(),
            [670.0, 0.0, 4_926_000.0],
            &[("Tenon", &[600.0])],
        ),
    ];
    for (name, mut model, [length, start, volume], processings) in cases {
        let exported = export(&model);
        // That a hole is in no wood is said, as in the program.
        let is_known = |note: &Message| note.en.contains("The bore does not go through");
        assert!(exported.notes.iter().all(is_known), "{:?}", exported.notes);
        let parts = exported.root.kid("Project").kid("Parts");
        let part = parts.all("Part").last().unwrap();
        let found: f64 = part.a("Length").parse().unwrap();
        assert!((found - length).abs() < 1e-3, "{name}: {found} long");
        let written = &part.kid("Processings").kids;
        let count: usize = processings.iter().map(|(_, places)| places.len()).sum();
        assert_eq!(written.len(), count, "{name}");
        for (kind, places) in processings {
            let mut found: Vec<f64> = written
                .iter()
                .filter(|own| own.name == *kind)
                .map(|own| own.f("StartX"))
                .collect();
            found.sort_by(f64::total_cmp);
            let is_right = found.len() == places.len()
                && found.iter().zip(*places).all(|(a, b)| (a - b).abs() < 1e-5);
            assert!(is_right, "{name}: {kind} at {found:?}");
        }
        let id = all_ids(&model).pop().unwrap();
        let (_, solid) = solids(part).pop().unwrap();
        let taken = solid.volume().unwrap();
        assert!((taken - volume).abs() < 1.0, "{name}: {taken}");
        if name != "a tenon" {
            let at = solid.bounds().unwrap().min.x;
            assert!((at - start).abs() < 1e-3, "{name}: starts at {at}");
        }
        // The program has no hole whose axis is beside the timber, and names it when it reads one.
        for issue in model.part(id).unwrap().issues {
            model.remove_joint(issue.joint).unwrap();
        }
        if name != "the rim of a hole in the end" {
            assert!(assert_same_solids(&model, &exported, name).contains_key(&id.0));
        }
    }

    // Two that differ only in what is cut off are one part, each in its place: from 300 and from 1000 on.
    let mut model = drawn_longer(3000.0, &slanting, &[], false);
    let place = frame([700.0, 500.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let other = beam(&mut model, place, 100.0, 200.0, 2450.0);
    for (x, normal) in slanting {
        let cut = PlaneCut {
            element: other,
            point: v([x, 0.0, 0.0]),
            normal: v(normal),
            keep: v([1500.0, 50.0, 100.0]),
        };
        model.add_joint(JointParams::PlaneCut(cut)).unwrap();
    }
    let exported = export(&model);
    let part = exported.root.kid("Project").kid("Parts").kid("Part");
    assert_eq!((part.a("Count"), part.a("Length")), ("2", "2100"));
    assert_same_solids(&model, &exported, "drawn longer");
}

/// The sheet over the wall of a dormer: 22 thick, 1250 wide, below 1183.89 long and above 2179.0, bevelled along its slanting edge
/// and along its lower one. The bevels lean by 25.34 and 37.24 degrees and leave the edges of the underside where they are.
///
/// Of an edge l long a bevel takes l x 22 x 22 tan a / 2; the two meet at the corner.
fn bevelled_sheet(both: bool) -> (Model, f64) {
    let corners = [
        [0.0, 0.0],
        [1_183.892_123_4, 0.0],
        [2_178.996_871_3, 1250.0],
        [0.0, 1250.0],
    ];
    let outline = corners.map(frato_geom::DVec2::from).to_vec();
    let mut model = Model::new();
    let place = frame([4354.9, 26.7, 4402.9], [0.0, 1.0, 0.0], [-0.8, 0.0, 0.6]);
    let sheet = Element::panel(place, Region::new(outline, Vec::new()).unwrap(), 22.0).unwrap();
    let element = model.add_element(sheet).unwrap();
    let edge = v([995.104_747_9, 1250.0, 0.0]);
    let out = v([1250.0, -995.104_747_9, 0.0]).normalize();
    let (slant, foot) = (25.336_354_f64.to_radians(), 37.242_257_f64.to_radians());
    let mut bevels = vec![(v([1_183.892_123_4, 0.0, 0.0]), out, slant)];
    if both {
        bevels.push((DVec3::ZERO, DVec3::NEG_Y, foot));
    }
    for (point, out, lean) in bevels {
        let cut = PlaneCut {
            element,
            point,
            normal: out * lean.cos() + DVec3::Z * lean.sin(),
            keep: v([500.0, 600.0, 11.0]),
        };
        model.add_joint(JointParams::PlaneCut(cut)).unwrap();
    }
    // At the height z the slanting edge has moved in by z tan a, and what is left is a trapezoid.
    let area = |z: f64| {
        let low = if both { z * foot.tan() } else { 0.0 };
        let run = edge.x / edge.y;
        let back = z * slant.tan() * edge.length() / edge.y;
        let long = |y: f64| 1_183.892_123_4 + y * run - back;
        (long(low) + long(1250.0)) / 2.0 * (1250.0 - low)
    };
    // Simpson's rule is exact for a square of z.
    let volume = 22.0 / 6.0 * (area(0.0) + 4.0 * area(11.0) + area(22.0));
    (model, volume)
}

#[test]
fn notches_and_panels_rebuild_the_solids() {
    for both in [false, true] {
        let (sheet, volume) = bevelled_sheet(both);
        // Rounded as they are in the file, the bevels miss the edges by 1e-5 mm, and the kernel makes no solid of that.
        // Our reader puts them on the edge again.
        assert_read_back(&sheet, &export(&sheet), "bevelled sheet");
        let part = sheet.parts().pop().unwrap().1.unwrap();
        let cuts: Vec<_> = part.cuts.iter().map(|c| c.cut.clone()).collect();
        let found = Solid::build(&part.blank, &cuts).unwrap().volume().unwrap();
        assert!((found - volume).abs() < 1.0, "{found} against {volume}");
    }
    check_three_ways(
        "notch square",
        || notch_scene(false, 1000.0),
        0,
        &[("Lap", 1)],
    );
    check_three_ways(
        "notch blind",
        || notch_scene(false, 440.0),
        0,
        // Open at the front and at the top, so at an edge.
        &[("Lap", 1)],
    );
    // At an angle its mouth lies outside of the part, so it is no mortise.
    check_three_ways(
        "notch blind askew",
        || {
            let mut model = Model::new();
            let lying = frame([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
            let host = beam(&mut model, lying, 100.0, 200.0, 2000.0);
            let along = [0.5, 0.75_f64.sqrt(), 0.0];
            let askew = frame([800.0, -300.0, 140.0], along, [0.0, 0.0, 1.0]);
            let guest = beam(&mut model, askew, 60.0, 60.0, 400.0);
            let notch = Notch {
                hosts: vec![host],
                guests: vec![guest],
                clearance: 2.0,
            };
            model.add_joint(JointParams::Notch(notch)).unwrap();
            model
        },
        0,
        &[("Pocket", 1)],
    );
    // The round guest is a box in the file, and the note says so.
    check_three_ways(
        "notch round",
        || notch_scene(true, 1000.0),
        1,
        &[("Drilling", 1)],
    );
    check_three_ways(
        "notch round blind",
        || notch_scene(true, 440.0),
        1,
        &[("Drilling", 1)],
    );
    let panel = panel_scene();
    let exported = export(&panel);
    assert_same_solids(&panel, &exported, "panel");
    assert_eq!(kinds_of(&exported), [("Drilling".to_owned(), 2)]);
}

const FRAC_PI_2: f64 = PI / 2.0;

/// What cannot be written is named once for each kind, in both languages, with its count and the
/// parts, and the rest of the file stays right.
#[test]
fn what_is_left_out_is_named() {
    let mut model = Model::new();
    let level = |y: f64| frame([0.0, y, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let first = beam(&mut model, level(0.0), 100.0, 100.0, 2000.0);
    let second = beam(&mut model, level(500.0), 100.0, 100.0, 2000.0);
    // Three holes inside of two beams that no drill gets to.
    for (id, x, y) in [
        (first, 300.0, 50.0),
        (first, 600.0, 50.0),
        (second, 300.0, 550.0),
    ] {
        let hole = Drilling {
            elements: vec![id],
            origin: v([x, y, 70.0]),
            direction: v([1.0, 0.0, -1.0]),
            diameter: 10.0,
            depth: Some(50.0),
            anchor: None,
        };
        model.add_joint(JointParams::Drilling(hole)).unwrap();
    }
    // A plane that leaves the direction of the beam by 0.03 degrees; BTLx begins at 0.1.
    let ripped = PlaneCut {
        element: second,
        point: v([0.0, 50.0, 90.0]),
        normal: v([0.0005, 0.0, 1.0]),
        keep: v([0.0, 50.0, 0.0]),
    };
    model.add_joint(JointParams::PlaneCut(ripped)).unwrap();
    for y in [1000.0, 1500.0] {
        let body = Body {
            section: Section::Rect {
                width: 100.0,
                height: 100.0,
            },
            length: 500.0,
            brep: SharedBrep::new(bodies::cuboid([500.0, 100.0, 100.0])).unwrap(),
            source: String::new(),
            profile: None,
        };
        let body = Element::body(level(y), body).unwrap();
        model.add_element(body).unwrap();
    }
    let exported = export(&model);
    assert_eq!(exported.xml.matches("<Part ").count(), 2);
    assert_eq!(kinds_of(&exported), []);
    let starts = [
        (
            "Drilling, 3 times, parts #1, #2: ",
            "Bohrung, 3-mal, Bauteile #1, #2: ",
        ),
        (
            "Plane cut, 1 time, part #2: ",
            "Ebenenschnitt, 1-mal, Bauteil #2: ",
        ),
        (
            "Body of another program, 2 times, parts #3, #4: ",
            "Körper aus einem anderen Programm, 2-mal, Bauteile #3, #4: ",
        ),
    ];
    assert_eq!(exported.notes.len(), starts.len(), "{:?}", exported.notes);
    for (note, (en, de)) in exported.notes.iter().zip(starts) {
        assert!(note.en.starts_with(en), "{}", note.en);
        assert!(note.en.ends_with("Not in the BTLx file."), "{}", note.en);
        assert!(note.de.starts_with(de), "{}", note.de);
        assert!(note.de.ends_with("Fehlt in der BTLx-Datei."), "{}", note.de);
    }
}

/// A screw of 8 from above through two timbers of 200 that lie on each other. The lower one is then moved down.
/// It is told when that one loses its bore, but not that the thread is short where the screw is made all the same.
#[test]
fn a_timber_without_its_bore_is_told_and_a_short_thread_is_not() {
    let too_short = "The fastener is 260 mm long, it takes 318 mm. The joint does not cut the part";
    for (length, thread_hole, down, bores, told) in [
        (260.0, 5.0, 70.0, 1, Some(too_short)),
        // 30 of the thread sit, it takes 48. No hole is wanted for them.
        (230.0, 0.0, 0.0, 1, None),
    ] {
        let mut model = Model::new();
        let lies = |z: f64| frame([0.0, 0.0, z], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        beam(&mut model, lies(200.0), 100.0, 200.0, 3000.0);
        let lower = beam(&mut model, lies(0.0), 100.0, 200.0, 3000.0);
        let mut parts = FastenerParts::new(FastenerKind::Screw, 8.0);
        parts.length = Some(length);
        parts.hole = Some(5.0);
        parts.thread_hole = Some(thread_hole);
        let at = Placement {
            start: v([500.0, 50.0, 400.0]),
            direction: DVec3::NEG_Z,
            reach: None,
            along: None,
            across: None,
            count: 1,
            spacing: None,
            rows: 1,
            row_spacing: None,
            slot: None,
        };
        let screw = fastener::place(&model, &parts, &at, None).unwrap();
        model
            .add_joint(JointParams::Fastener(Box::new(screw)))
            .unwrap();
        model.move_elements(&[lower], v([0.0, 0.0, -down])).unwrap();
        let exported = export(&model);
        assert_eq!(kinds_of(&exported), [("Drilling".to_owned(), bores)]);
        let notes = &exported.notes;
        assert_eq!(notes.len(), usize::from(told.is_some()), "{notes:?}");
        assert!(
            told.is_none_or(|why| notes[0].en.contains(why)),
            "{notes:?}"
        );
    }
}

/// A log of 60 lies on a sill of 200, its axis 10 over the top, so that it leaves a hollow and no hole.
#[test]
fn a_round_notch_that_is_no_hole_is_named_as_a_hollow() {
    let mut model = Model::new();
    let lying = frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let host = beam(&mut model, lying, 100.0, 200.0, 2000.0);
    let across = frame([1000.0, -400.0, 180.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let log = Element::beam(across, Section::Round { diameter: 60.0 }, 1000.0).unwrap();
    let log = model.add_element(log).unwrap();
    let notch = Notch {
        hosts: vec![host],
        guests: vec![log],
        clearance: 0.0,
    };
    model.add_joint(JointParams::Notch(notch)).unwrap();
    let notes = export(&model).notes;
    let told = |de: &str, en: &str| {
        notes
            .iter()
            .filter(|n| n.de.contains(de) && n.en.contains(en))
            .count()
    };
    let hollow = told("Die Ausklinkung ist rund", "The notch is round");
    let hole = told("Bohrung trifft", "hole does not meet");
    assert_eq!((hollow, hole), (1, 0), "{notes:?}");
}

#[test]
fn equal_parts_share_one_entry_and_names_are_escaped() {
    let mut model = Model::new();
    let mut element = Element::beam(
        Frame::WORLD,
        Section::Rect {
            width: 60.0,
            height: 120.0,
        },
        3000.0,
    )
    .unwrap();
    element.attributes.name = "Stiel \"Ä\" <1> & 'x'\u{1}".into();
    element.attributes.material = "C24".into();
    let id = model.add_element(element).unwrap();
    model.copy_elements(&[id], v([0.0, 500.0, 0.0]), 3).unwrap();
    let exported = export(&model);
    let parts: Vec<&El> = exported
        .root
        .kid("Project")
        .kid("Parts")
        .all("Part")
        .collect();
    assert_eq!(parts.len(), 1);
    let part = parts[0];
    assert_eq!(part.a("Count"), "4");
    assert_eq!(part.a("Designation"), "Stiel \"Ä\" <1> & 'x' ");
    assert_eq!(part.a("Material"), "C24");
    let guids: Vec<&str> = part
        .kid("Transformations")
        .all("Transformation")
        .map(|t| t.a("GUID"))
        .collect();
    assert_eq!(guids.len(), 4);
    for (i, a) in guids.iter().enumerate() {
        assert_eq!(a.len(), 38);
        assert!(guids[i + 1..].iter().all(|b| a != b));
    }
    assert_eq!(exported.root.a("Version"), "2.1.0");
    assert_eq!(exported.root.a("xmlns"), "https://www.design2machine.com");
    assert_eq!(
        exported
            .root
            .kid("FileHistory")
            .kid("InitialExportProgram")
            .a("Date"),
        "2026-12-22"
    );
    assert_same_solids(&model, &exported, "copies");
    // The same input gives the same file.
    assert_eq!(exported.xml, export(&model).xml);

    // Joined timbers are equal too, though every pair has a joint of its own; all are named.
    let mut joined = tenon_scene(Face::ZMax, End::End, 0.0, 70.0);
    let pair = all_ids(&joined);
    for (id, name) in pair.iter().zip(["Schwelle", "Pfosten"]) {
        let mut element = joined.element(*id).unwrap().clone();
        element.attributes.name = name.into();
        joined.replace_element(*id, element).unwrap();
    }
    joined
        .copy_elements(&pair, v([0.0, 900.0, 0.0]), 2)
        .unwrap();
    let exported = export(&joined);
    let parts = exported.root.kid("Project").kid("Parts");
    let named: Vec<(&str, usize)> = parts
        .all("Part")
        .map(|part| {
            let [processing] = part.kid("Processings").kids.as_slice() else {
                panic!("one joint, one processing");
            };
            let joints = processing.kid("UserAttributes").kid("UserAttribute");
            (part.a("Count"), joints.a("Value").split(',').count())
        })
        .collect();
    assert_eq!(named, [("3", 3), ("3", 3)]);
}

#[test]
fn each_hole_names_its_own_joint_on_every_equal_piece() {
    let mut model = Model::new();
    let [a, b] = [0., 300.].map(|y| {
        let f = Frame::WORLD.moved(DVec3::Y * y).unwrap();
        beam(&mut model, f, 100., 200., 1000.)
    });
    let at = Placement {
        start: v([250., 50., 200.]),
        direction: DVec3::NEG_Z,
        reach: None,
        along: Some(DVec3::X),
        across: None,
        count: 2,
        spacing: Some(400.),
        rows: 1,
        row_spacing: None,
        slot: None,
    };
    let parts = FastenerParts::new(FastenerKind::Bore, 12.);
    let row = fastener::place(&model, &parts, &at, None).unwrap();
    model
        .add_joint(JointParams::Fastener(Box::new(row)))
        .unwrap();
    // Row at 250 and 250+400 on a, drilled in reverse order on b.
    // The cross bore at 500 goes through both pieces in one pass.
    for (elements, origin, direction) in [
        (vec![b], [650., 350., 200.], DVec3::NEG_Z),
        (vec![b], [250., 350., 200.], DVec3::NEG_Z),
        (vec![a, b], [500., 0., 100.], DVec3::Y),
    ] {
        let hole = Drilling {
            elements,
            origin: v(origin),
            direction,
            diameter: 12.,
            depth: None,
            anchor: None,
        };
        model.add_joint(JointParams::Drilling(hole)).unwrap();
    }
    let exported = export(&model);
    let part = exported.root.kid("Project").kid("Parts").kid("Part");
    let holes = part.kid("Processings").all("Drilling").map(|d| {
        let ids = d.kid("UserAttributes").kid("UserAttribute").a("Value");
        (d.f("StartX"), d.f("Diameter"), ids)
    });
    let expected = [
        (250., 12., "J1,J3"),
        (650., 12., "J1,J2"),
        (500., 12., "J4,J4"),
    ];
    assert_eq!(holes.collect::<Vec<_>>(), expected);
}

fn nail_row(kind: NailKind, from: [f64; 3], to: [f64; 3], count: u32) -> NailRow {
    NailRow {
        kind,
        diameter: 2.8,
        length: 65.0,
        from: v(from),
        to: v(to),
        count,
    }
}

/// Four equal sheets with rows of nails on top, of screws below and staples. The same rows in another order and
/// direction are the same; another number makes another part of the file.
fn nailed() -> (Model, BTreeMap<ElementId, Vec<NailRow>>) {
    let mut model = Model::new();
    let outline = Region::rectangle(1250.0, 2700.0).unwrap();
    let sheet = Element::panel(
        frame([0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        outline,
        15.0,
    );
    let first = model.add_element(sheet.unwrap()).unwrap();
    model
        .copy_elements(&[first], v([0.0, 2000.0, 0.0]), 3)
        .unwrap();
    let staple = NailKind::Staple { crown: 11.0 };
    let rows = vec![
        nail_row(NailKind::Nail, [15.0, 30.0, 15.0], [15.0, 2670.0, 15.0], 19),
        nail_row(NailKind::Screw, [30.0, 30.0, 0.0], [1220.0, 30.0, 0.0], 8),
        nail_row(staple, [30.0, 90.0, 15.0], [1220.0, 90.0, 15.0], 8),
        nail_row(staple, [30.0, 900.0, 15.0], [30.0, 900.0, 15.0], 1),
    ];
    let mut turned = rows.clone();
    turned.reverse();
    for row in &mut turned {
        std::mem::swap(&mut row.from, &mut row.to);
    }
    let mut fewer = rows.clone();
    fewer[0].count = 10;
    let nails = [rows.clone(), turned, fewer, rows];
    (
        model.clone(),
        all_ids(&model).into_iter().zip(nails).collect(),
    )
}

#[test]
fn rows_of_fasteners_belong_to_the_part() {
    let (model, nails) = nailed();
    let exported = export_nailed(&model, BTreeMap::new(), nails);
    let parts = exported.root.kid("Project").kid("Parts");
    let parts: Vec<&El> = parts.all("Part").collect();
    let counts: Vec<&str> = parts.iter().map(|part| part.a("Count")).collect();
    assert_eq!(counts, ["3", "1"]);

    let user = |own: &El| -> Vec<(String, String)> {
        let all = own.kid("UserAttributes").kids.iter();
        all.map(|own| (own.a("Name").to_owned(), own.a("Value").to_owned()))
            .collect()
    };
    let has = |own: &El, name: &str| {
        let own = user(own).into_iter().find(|(key, _)| key == name);
        own.map(|(_, value)| value)
    };
    let [nail, screw, staple] = parts[0].kid("Processings").kids.as_slice() else {
        panic!("three rows");
    };
    // 2640 / 18 and 1190 / 7.
    for (own, name, side, spacing) in [
        (nail, "NailContour", "3", 146.667),
        (screw, "ScrewContour", "1", 170.0),
        (staple, "CrampContour", "3", 170.0),
    ] {
        assert_eq!((own.name.as_str(), own.a("ReferencePlaneID")), (name, side));
        let written: f64 = own
            .kid("Contour")
            .kid("Line")
            .a("NailSpacing")
            .parse()
            .unwrap();
        assert!((written - spacing).abs() < 1e-3, "{name}: {written}");
        assert!(has(own, "FratoCAD.Joint").is_none());
    }
    let is = |own: &El, name: &str, value: &str| has(own, name).as_deref() == Some(value);
    assert!(is(nail, "FratoCAD.Count", "19") && is(nail, "FratoCAD.Diameter", "2.8"));
    assert_eq!(nail.kid("Contour").a("NailLength"), "65");
    assert_eq!(screw.kid("Contour").a("ScrewLength"), "65");
    assert_eq!(screw.kid("Contour").kid("Line").a("ScrewDiameter"), "2.8");
    assert!(is(staple, "FratoCAD.Crown", "11") && is(staple, "FratoCAD.Length", "65"));
    // The single one of each sheet stands in the notes, and the reader passes over the rows.
    assert_eq!(exported.notes.len(), 1, "{:?}", exported.notes);
    assert!(
        exported.notes[0]
            .de
            .contains("Einzelnes Befestigungsmittel")
    );
    let read = read_btlx(exported.xml.as_bytes()).unwrap();
    let marks: Vec<usize> = read.parts.iter().map(|part| part.unread.marks).collect();
    assert_eq!(marks, [3, 3]);
}

#[test]
fn processing_numbers_are_unique_and_the_file_is_well_formed() {
    let model = tenon_scene(Face::ZMax, End::Start, 0.3, 70.0);
    let exported = export(&model);
    for part in exported.root.kid("Project").kid("Parts").all("Part") {
        let Some(processings) = part.opt("Processings") else {
            continue;
        };
        let mut numbers: Vec<u32> = processings
            .kids
            .iter()
            .map(|p| p.a("ProcessID").parse().unwrap())
            .collect();
        let count = numbers.len();
        numbers.sort_unstable();
        numbers.dedup();
        assert_eq!(numbers.len(), count);
        for p in &processings.kids {
            assert_eq!(p.a("Process"), "yes");
            let side: u32 = p.a("ReferencePlaneID").parse().unwrap();
            assert!((1..=6).contains(&side));
            assert!(
                p.kid("UserAttributes")
                    .kid("UserAttribute")
                    .a("Value")
                    .starts_with('J')
            );
        }
    }
}

#[test]
fn empty_models_hostile_lists_and_limits() {
    let model = Model::new();
    let none = Positions::default();
    let (bytes, notes) = export_btlx(&project(), &model, &[], &none).unwrap();
    let root = parse(std::str::from_utf8(&bytes).unwrap());
    assert!(root.kid("Project").opt("Parts").is_none());
    assert!(notes.is_empty());

    let mut model = Model::new();
    let id = beam(&mut model, Frame::WORLD, 100.0, 100.0, 1000.0);
    let part = model.part(id).unwrap();
    assert_eq!(
        export_btlx(&project(), &model, &[part.clone(), part.clone()], &none).unwrap_err(),
        BtlxError::Duplicate(id)
    );
    let other = Model::new();
    assert_eq!(
        export_btlx(&project(), &other, std::slice::from_ref(&part), &none).unwrap_err(),
        BtlxError::UnknownElement(id)
    );
    let many = vec![part; frato_io_btlx::MAX_PARTS + 1];
    assert!(matches!(
        export_btlx(&project(), &model, &many, &none).unwrap_err(),
        BtlxError::Limit(_)
    ));

    // An auxiliary element is left out on purpose, so without a word; a bad timestamp is left out of
    // the head.
    let mut model = Model::new();
    let mut element = Element::beam(
        Frame::WORLD,
        Section::Rect {
            width: 50.0,
            height: 50.0,
        },
        500.0,
    )
    .unwrap();
    element.role = Role::Auxiliary;
    let id = model.add_element(element).unwrap();
    let mut bad = project();
    bad.timestamp = "yesterday".into();
    let (bytes, notes) = export_btlx(&bad, &model, &[model.part(id).unwrap()], &none).unwrap();
    let root = parse(std::str::from_utf8(&bytes).unwrap());
    assert_eq!(notes, []);
    assert!(root.kid("Project").kids.is_empty());
    assert!(
        !root
            .kid("FileHistory")
            .kid("InitialExportProgram")
            .attrs
            .contains_key("Date")
    );
}

/// Writes files for the check against the schema, which needs a validator outside Rust (see
/// `docs/specs/btlx.md`). Run with `--ignored`.
#[test]
#[ignore = "writes sample files for the check against the schema"]
fn dump_samples() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("btlx-samples");
    std::fs::create_dir_all(&dir).unwrap();
    let mut named = Model::new();
    let mut element = Element::beam(
        Frame::WORLD,
        Section::Rect {
            width: 60.0,
            height: 120.0,
        },
        3000.0,
    )
    .unwrap();
    element.attributes.name = "Stiel \"Ä\" <1> & 'x'".into();
    element.attributes.group = "Wand".into();
    element.attributes.subgroup = "Ost".into();
    element.attributes.material = "C24".into();
    element.attributes.comment = "ohne Rinde".into();
    element
        .attributes
        .user
        .insert("Lieferant".into(), "Säge & Söhne".into());
    let id = named.add_element(element).unwrap();
    named.copy_elements(&[id], v([0.0, 500.0, 0.0]), 2).unwrap();
    let models = [
        ("end-cuts", end_cuts()),
        ("ridge-trim-plane", ridge_trim_plane()),
        ("drillings", drillings()),
        (
            "tenon-ymin-end",
            tenon_scene(Face::YMin, End::End, 0.0, 70.0),
        ),
        (
            "tenon-zmax-start-rolled",
            tenon_scene(Face::ZMax, End::Start, 0.52, 70.0),
        ),
        ("lap-60", lap_scene(60.0, 0.5, 1.0, None)),
        ("splice", splice_scene(Face::ZMax)),
        ("notch", notch_scene(false, 440.0)),
        ("notch-round", notch_scene(true, 1000.0)),
        ("panel", panel_scene()),
        ("named-copies", named),
        ("empty", Model::new()),
    ];
    let (model, nails) = nailed();
    let exported = export_nailed(&model, BTreeMap::new(), nails);
    std::fs::write(dir.join("nailed.btlx"), exported.xml).unwrap();
    for (name, model) in models.into_iter().chain(timber_joints::samples()) {
        let exported = export(&model);
        std::fs::write(dir.join(format!("{name}.btlx")), exported.xml).unwrap();
    }
}

/// At mid-height the end cut and the axis meet at x = 200. The mean length left is 1300,
/// and the hole runs through 100 vertically, at 45 degrees. The file names the hole first.
#[test]
fn the_end_cut_does_not_move_a_hole_on_import() {
    for (x, direction, depth, run, z) in [
        (100.0, [1.0, 0.0, -1.0], None, 100.0 * 2.0_f64.sqrt(), 50.0),
        // The blind bore starts above uncut wood and stops at mid-height.
        (250.0, [0.0, 0.0, -1.0], Some(100.0), 100.0, 150.0),
    ] {
        let mut model = Model::new();
        let element = beam(&mut model, Frame::WORLD, 100.0, 200.0, 1500.0);
        model
            .add_joint(JointParams::Drilling(Drilling {
                elements: vec![element],
                origin: v([x, 50.0, 200.0]),
                direction: v(direction),
                diameter: 14.0,
                depth,
                anchor: None,
            }))
            .unwrap();
        model
            .add_joint(JointParams::PlaneCut(PlaneCut {
                element,
                point: v([200.0, 0.0, 100.0]),
                normal: v([1.0, 0.0, 0.36]),
                keep: v([1000.0, 50.0, 100.0]),
            }))
            .unwrap();
        let exported = export(&model);
        let read = read_btlx(exported.xml.as_bytes()).unwrap();
        let part = &read.parts[0];
        let frame = part.frames[0];
        let mut back = Model::new();
        let id = back.add_element(part.element(frame).unwrap()).unwrap();
        for joint in part.joints(id, &frame) {
            back.add_joint(joint).unwrap();
        }
        if depth.is_some() {
            let written = |file: &Exported| {
                let part = file.root.kid("Project").kid("Parts").kid("Part");
                let hole = part.kid("Processings").kid("Drilling");
                [hole.f("StartX"), hole.f("StartY"), hole.f("Depth")]
            };
            assert_eq!(written(&exported), written(&export(&back)));
        }
        let expected = 1300.0 * 100.0 * 200.0 - run * std::f64::consts::PI * 49.0;
        for (m, i) in [(&model, element), (&back, id)] {
            let solid = solid_of(m, i);
            // At x = 250 the axis passes y = 50. Probe the last tenth
            // inside the radius and the first tenth outside it on the finished solid.
            for (y, wood) in [(56.9, false), (57.1, true)] {
                let at = v([250.0, y, z]) - DVec3::splat(0.05);
                let cube =
                    frato_geom::Shape::block(Frame::WORLD.moved(at).unwrap(), DVec3::splat(0.1))
                        .unwrap();
                let probe = Solid::from_shape(&cube).unwrap();
                assert_eq!(
                    solid.common(&probe, &Frame::WORLD).unwrap().is_some(),
                    wood,
                    "y = {y}"
                );
            }
            let volume = solid.volume().unwrap();
            assert!(
                (volume - expected).abs() < 1.0,
                "{volume} instead of {expected}"
            );
        }
    }
}

/// Axis 7 down in 25, so the rim trails the centre by 35 × 24/25 = 33.6 vertically.
/// Ten more along the axis puts the centre 2.8 outside. 33.6 / 0.28 = 120 clears the rim.
/// At a square exit the floor on the face already clears it.
#[test]
fn a_bore_with_only_part_of_its_mouth_open_is_named() {
    for (below, y) in [
        (0.0, 60.0),
        (0.005, 60.0),
        (5.0, 60.0),
        (10.0, 60.0),
        (15.0, 60.0),
        (5.0, 0.0),
    ] {
        let start = [100.0, y, 180.0 - below];
        let at_entry = below <= 0.005;
        let slope = [0.96, 0.0, -0.28];
        let to_face = start[2] / 0.28;
        for (direction, length, partial) in [
            (slope, to_face + 10.0, !at_entry),
            (slope, to_face + 119.9, !at_entry),
            (slope, to_face + 120.1, false),
            ([0.0, 0.0, -1.0], start[2], false),
        ] {
            let model = bored(920.0, start, direction, length);
            let exported = export(&model);
            assert_eq!(kinds_of(&exported), [("Drilling".to_owned(), 1)]);
            if at_entry {
                let part = exported.root.kid("Project").kid("Parts").kid("Part");
                assert_eq!(
                    part.kid("Processings")
                        .kid("Drilling")
                        .a("ReferencePlaneID"),
                    "3"
                );
            }
            let notes = &exported.notes;
            assert_eq!(
                notes.len(),
                usize::from(partial),
                "{start:?} {length} {notes:?}"
            );
            if partial {
                assert!(
                    notes[0]
                        .en
                        .starts_with("Drilling, 1 time, part #1 (bore #1): ")
                        && notes[0].en.contains("whole mouth"),
                    "{notes:?}"
                );
            }
        }
    }

    // Both ends inside, even though only 0.005 remains at the bottom.
    let inside = bored(920.0, [100.0, 60.0, 100.0], [0.0, 0.0, -1.0], 99.995);
    let omitted = export(&inside);
    assert!(kinds_of(&omitted).is_empty());
    assert_eq!(omitted.notes.len(), 1);
    assert!(omitted.notes[0].en.contains("inside the part"));

    // One number and one warning for two equal parts.
    let mut pair = bored(920.0, [100.0, 60.0, 175.0], [0.96, 0.0, -0.28], 635.0);
    pair.copy_elements(&[ElementId(1)], DVec3::Y * 300.0, 1)
        .unwrap();
    let file = export(&pair);
    let parts = file.root.kid("Project").kid("Parts");
    assert_eq!(parts.all("Part").count(), 1);
    assert_eq!(parts.kid("Part").a("Count"), "2");
    assert_eq!(file.notes.len(), 1);
    assert!(
        file.notes[0].en.contains("#1 (bore #1), #2 (bore #2)"),
        "{:?}",
        file.notes
    );
    assert!(file.notes[0].en.contains("whole mouth"));
}
